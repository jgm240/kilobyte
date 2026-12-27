// kbupdate-mac: updates Megabyte on this Mac's disk from macOS, without
// starting it. A little Linux machine (macOS's own Virtualization framework)
// starts Megabyte's own kernel with its partition attached, and Megabyte's own
// updater installs the update there. See kbupdate-run.sh and kbvm.sh.
import AppKit
import SwiftUI

let steps = ["Finding Megabyte", "Starting the network", "Asking GitHub", "Downloading", "Checking the download", "Installing", "Finishing"]

enum Phase: Equatable { case idle, running, done, failed, stopped }

@MainActor
final class Updater: ObservableObject {
    @Published var phase = Phase.idle
    @Published var step = -1
    @Published var mode = "check"
    @Published var bytes = 0
    @Published var found = ""
    @Published var versions: (String, String)? = nil
    @Published var result = ""
    @Published var log: [String] = []
    @Published var installing = ""
    @Published var stopping = false
    private var logURL: URL?
    private var stopURL: URL?
    private var read = 0
    private var timer: Timer?
    private var activity: NSObjectProtocol?
    private var lastBytes = 0
    private var lastAt = Date()
    @Published var speed = 0.0
    let partition: String

    init() {
        partition = Updater.findPartition()
    }

    /// A Linux partition on the internal disk (macOS can say that much without
    /// administrator rights; the helper checks that it really is Megabyte's).
    static func findPartition() -> String {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/usr/sbin/diskutil")
        p.arguments = ["list", "internal"]
        let out = Pipe()
        p.standardOutput = out
        try? p.run()
        p.waitUntilExit()
        let text = String(data: out.fileHandleForReading.readDataToEndOfFile(), encoding: .utf8) ?? ""
        for line in text.split(separator: "\n") where line.contains("Linux Filesystem") {
            let w = line.split(separator: " ")
            if let dev = w.last, let i = w.firstIndex(where: { $0.hasSuffix("GB") || $0.hasSuffix("TB") }), i > 0 {
                return "\(dev), \(w[i - 1]) \(w[i])"
            }
            if let dev = w.last { return String(dev) }
        }
        return ""
    }

    var busy: Bool { phase == .running }

    func start(_ mode: String) {
        guard !busy else { return }
        self.mode = mode
        (phase, step, bytes, versions, result, log, installing, stopping, read, speed) = (.running, 0, 0, nil, "", [], "", false, 0, 0)
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("kbupdate-mac-\(ProcessInfo.processInfo.processIdentifier)")
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let logURL = dir.appendingPathComponent("run.log"), stopURL = dir.appendingPathComponent("stop")
        try? FileManager.default.removeItem(at: stopURL)
        FileManager.default.createFile(atPath: logURL.path, contents: nil)
        (self.logURL, self.stopURL) = (logURL, stopURL)
        // (the Mac does not go to sleep in the middle of it)
        activity = ProcessInfo.processInfo.beginActivity(options: [.idleSystemSleepDisabled, .userInitiated], reason: "Updating Megabyte")
        let helper = Bundle.main.url(forResource: "kbupdate-run", withExtension: "sh")!.path
        func q(_ s: String) -> String { "'" + s.replacingOccurrences(of: "'", with: "'\\''") + "'" }
        let shell = "/bin/bash \(q(helper)) \(q(mode)) \(q(logURL.path)) \(q(stopURL.path))"
        let script = "do shell script \"\(shell.replacingOccurrences(of: "\\", with: "\\\\").replacingOccurrences(of: "\"", with: "\\\""))\" with prompt \"kbupdate-mac wants to read Megabyte's partition on this Mac's disk\(mode == "update" ? " and update it" : "").\" with administrator privileges"
        timer = Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { [weak self] _ in Task { @MainActor in self?.poll() } }
        Task.detached {
            let p = Process()
            p.executableURL = URL(fileURLWithPath: "/usr/bin/osascript")
            p.arguments = ["-e", script]
            let err = Pipe()
            p.standardError = err
            try? p.run()
            p.waitUntilExit()
            let said = String(data: err.fileHandleForReading.readDataToEndOfFile(), encoding: .utf8) ?? ""
            let code = p.terminationStatus
            await MainActor.run { self.ended(code, said) }
        }
    }

    func stop() {
        guard busy, let stopURL, step < 5 else { return }
        stopping = true
        FileManager.default.createFile(atPath: stopURL.path, contents: nil)
    }

    private func ended(_ code: Int32, _ said: String) {
        poll()
        timer?.invalidate()
        if let activity { ProcessInfo.processInfo.endActivity(activity) }
        activity = nil
        guard phase == .running else { return }
        if said.contains("-128") {
            (phase, result) = (.stopped, "Nothing was done: the password was not given.")
        } else if code != 0 {
            (phase, result) = (.failed, said.isEmpty ? "The helper did not run." : said.trimmingCharacters(in: .whitespacesAndNewlines))
        } else if result.isEmpty {
            (phase, result) = (.failed, "The little machine ended without saying why. See the details.")
        }
    }

    private func poll() {
        guard let logURL, let data = try? Data(contentsOf: logURL), data.count > read else { return }
        let new = String(decoding: data[read...], as: UTF8.self)
        guard let cut = new.lastIndex(of: "\n") else { return }
        read += new[...cut].utf8.count
        for line in new[...cut].split(separator: "\n", omittingEmptySubsequences: true) {
            take(String(line))
        }
    }

    private func take(_ line: String) {
        guard line.hasPrefix("KBVM ") else {
            log.append(line)
            return
        }
        let rest = String(line.dropFirst(5))
        let (word, text) = rest.firstIndex(of: " ").map { (String(rest[..<$0]), String(rest[rest.index(after: $0)...])) } ?? (rest, "")
        switch word {
        case "step":
            let n = Int(text.split(separator: " ").first ?? "") ?? 0
            step = max(step, n)
            log.append("— \(text.drop(while: { $0 != " " }).trimmingCharacters(in: .whitespaces))")
        case "found": found = text
        case "progress":
            let b = Int(text) ?? 0
            let now = Date()
            if now.timeIntervalSince(lastAt) >= 2 {
                speed = Double(b - lastBytes) / now.timeIntervalSince(lastAt)
                (lastBytes, lastAt) = (b, now)
            }
            bytes = b
        case "version":
            let v = text.split(separator: " ").map(String.init)
            if v.count == 2 { versions = (v[0], v[1]) }
        case "uptodate":
            (phase, result) = (.done, "Megabyte is up to date (\(String(versions?.1.prefix(7) ?? "")).")
        case "checked":
            (phase, result) = (.done, "The update to \(String(versions?.1.prefix(7) ?? "")) is ready to install; it was downloaded and checked. Nothing was changed.")
        case "done":
            (phase, result) = (.done, "Megabyte was updated to \(text). It is ready the next time you start it.")
        case "error":
            (phase, result) = (.failed, text)
        case "stopped":
            (phase, result) = (.stopped, text)
        case "log":
            installing = text
            log.append(text)
        case "note": log.append(text)
        case "exit": break
        default: log.append(rest)
        }
    }
}

struct StepRow: View {
    let n: Int
    @ObservedObject var u: Updater
    var body: some View {
        HStack(spacing: 10) {
            Group {
                if u.step > n || (u.phase == .done && u.step >= n) {
                    Image(systemName: "checkmark.circle.fill").foregroundStyle(.green)
                } else if u.step == n && u.phase == .running {
                    ProgressView().controlSize(.small)
                } else if u.step == n && u.phase == .failed {
                    Image(systemName: "xmark.circle.fill").foregroundStyle(.red)
                } else {
                    Image(systemName: "circle").foregroundStyle(.tertiary)
                }
            }
            .frame(width: 18)
            Text(steps[n]).foregroundStyle(u.step >= n ? .primary : .secondary)
            Spacer()
            if n == 3 && u.step >= 3 && u.bytes > 0 {
                Text(String(format: "%.1f MB%@", Double(u.bytes) / 1e6, u.step == 3 && u.speed > 0 ? String(format: "  ·  %.0f KB/s", u.speed / 1e3) : "")).monospacedDigit().foregroundStyle(.secondary)
            }
        }
    }
}

struct ContentView: View {
    @StateObject var u: Updater
    @MainActor init(u: Updater? = nil) { _u = StateObject(wrappedValue: u ?? Updater()) }
    @State var details = false
    var progress: Double {
        guard u.step >= 0 else { return 0 }
        if u.phase == .done { return 1 }
        // (the download is the long part on a slow line: about 10 MB)
        let within = u.step == 3 ? min(Double(u.bytes) / 10.5e6, 0.95) : 0
        let last = u.mode == "check" ? 5.0 : 7.0
        return min((Double(u.step) + within) / last, 1)
    }
    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 12) {
                Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 52, height: 52)
                VStack(alignment: .leading, spacing: 3) {
                    Text("Update Megabyte").font(.title2.bold())
                    Text(u.partition.isEmpty ? "No Linux partition was found on this Mac's disk." : "Megabyte on this Mac's disk (\(u.partition)), updated from macOS: you do not have to start it.")
                        .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
            }
            GroupBox {
                VStack(alignment: .leading, spacing: 8) {
                    ForEach(0..<(u.mode == "check" ? 5 : steps.count), id: \.self) { StepRow(n: $0, u: u) }
                }
                .padding(6)
            }
            ProgressView(value: progress).progressViewStyle(.linear)
            if let v = u.versions {
                Text(v.0 == v.1 ? "Installed: \(v.0.prefix(7)), the newest." : "Installed: \(v.0.prefix(7))   →   newest: \(v.1.prefix(7))")
                    .font(.callout.monospaced()).foregroundStyle(.secondary)
            }
            if u.step == 5 && u.busy && !u.installing.isEmpty {
                Text(u.installing).font(.caption.monospaced()).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
            }
            if !u.result.isEmpty {
                Label(u.result, systemImage: u.phase == .done ? "checkmark.seal.fill" : u.phase == .stopped ? "pause.circle" : "exclamationmark.triangle.fill")
                    .foregroundStyle(u.phase == .done ? Color.green : u.phase == .stopped ? Color.secondary : Color.red)
                    .fixedSize(horizontal: false, vertical: true)
            }
            DisclosureGroup("Details", isExpanded: $details) {
                ScrollViewReader { sv in
                    ScrollView {
                        LazyVStack(alignment: .leading, spacing: 1) {
                            ForEach(Array(u.log.enumerated()), id: \.offset) { i, l in Text(l).font(.caption.monospaced()).textSelection(.enabled).id(i) }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .frame(height: 160)
                    .onChange(of: u.log.count) { _, n in sv.scrollTo(n - 1, anchor: .bottom) }
                }
            }
            HStack {
                if u.busy {
                    Button(u.stopping ? "Stopping…" : "Stop") { u.stop() }
                        .disabled(u.step >= 5 || u.stopping)
                        .help(u.step >= 5 ? "While it installs it cannot be stopped; it will finish soon." : "Nothing has been changed yet.")
                    if u.step >= 5 { Text("Installing: please wait, and keep this Mac on.").font(.callout).foregroundStyle(.secondary) }
                }
                Spacer()
                Button("Check") { u.start("check") }
                    .disabled(u.busy || u.partition.isEmpty)
                    .help("Download and check the newest Megabyte. Nothing is changed.")
                Button("Update") { u.start("update") }
                    .keyboardShortcut(.defaultAction)
                    .disabled(u.busy || u.partition.isEmpty)
                    .help("Download the newest Megabyte and install it.")
            }
        }
        .padding(20)
        .frame(width: 520)
    }
}

final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}

#if !SNAPSHOT
@main
struct KBUpdateApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) var delegate
    var body: some Scene {
        WindowGroup("kbupdate-mac") { ContentView() }
            .windowResizability(.contentSize)
    }
}
#endif
