// kbupdate-vm: runs the little Linux machine that updates Megabyte, with
// macOS's own Virtualization framework. Only the one partition given is
// attached, never a whole disk. What the machine says goes to standard
// output; this ends when it switches itself off.
//
//   kbupdate-vm KERNEL INITRD CMDLINE DISK [--readonly] [--esp PARTITION]
// The boot partition (--esp) is always attached read-only.
import Foundation
import Virtualization

func fail(_ t: String, _ code: Int32) -> Never {
    FileHandle.standardError.write("kbupdate-vm: \(t)\n".data(using: .utf8)!)
    exit(code)
}
let a = CommandLine.arguments
guard a.count >= 5 else { fail("usage: kbupdate-vm KERNEL INITRD CMDLINE DISK [--readonly] [--esp PARTITION]", 2) }
let readOnly = a.contains("--readonly")
let diskPath = a[4]
let espPath = a.firstIndex(of: "--esp").flatMap { $0 + 1 < a.count ? a[$0 + 1] : nil }
// (a whole disk is refused: /dev/disk0 has macOS on it)
for p in [diskPath, espPath].compactMap({ $0 }) where p.hasPrefix("/dev/") && p.range(of: #"^/dev/r?disk[0-9]+s[0-9]+$"#, options: .regularExpression) == nil {
    fail("only a partition (/dev/diskNsM) may be attached, not \(p)", 2)
}

let c = VZVirtualMachineConfiguration()
c.cpuCount = max(2, min(4, ProcessInfo.processInfo.processorCount))
c.memorySize = 3 << 30
let boot = VZLinuxBootLoader(kernelURL: URL(fileURLWithPath: a[1]))
boot.initialRamdiskURL = URL(fileURLWithPath: a[2])
boot.commandLine = a[3]
c.bootLoader = boot

func attach(_ path: String, readOnly: Bool) -> VZStorageDeviceAttachment {
    do {
        if path.hasPrefix("/dev/") {
            let fh = readOnly ? FileHandle(forReadingAtPath: path) : FileHandle(forUpdatingAtPath: path)
            guard let fh else { fail("\(path) cannot be opened (it needs administrator rights)", 3) }
            return try VZDiskBlockDeviceStorageDeviceAttachment(fileHandle: fh, readOnly: readOnly, synchronizationMode: .full)
        }
        return try VZDiskImageStorageDeviceAttachment(url: URL(fileURLWithPath: path), readOnly: readOnly, cachingMode: .automatic, synchronizationMode: .full)
    } catch {
        fail("\(path): \(error.localizedDescription)", 3)
    }
}
c.storageDevices = [VZVirtioBlockDeviceConfiguration(attachment: attach(diskPath, readOnly: readOnly))]
    + (espPath.map { [VZVirtioBlockDeviceConfiguration(attachment: attach($0, readOnly: true))] } ?? [])
let net = VZVirtioNetworkDeviceConfiguration()
net.attachment = VZNATNetworkDeviceAttachment()
c.networkDevices = [net]
c.entropyDevices = [VZVirtioEntropyDeviceConfiguration()]
let console = VZVirtioConsoleDeviceSerialPortConfiguration()
console.attachment = VZFileHandleSerialPortAttachment(fileHandleForReading: Pipe().fileHandleForReading, fileHandleForWriting: FileHandle.standardOutput)
c.serialPorts = [console]
do { try c.validate() } catch { fail("the machine: \(error.localizedDescription)", 4) }

final class Watch: NSObject, VZVirtualMachineDelegate {
    func guestDidStop(_ vm: VZVirtualMachine) { exit(0) }
    func virtualMachine(_ vm: VZVirtualMachine, didStopWithError error: Error) { fail("it stopped: \(error.localizedDescription)", 5) }
}
let vm = VZVirtualMachine(configuration: c)
let watch = Watch()
vm.delegate = watch
vm.start { r in
    if case .failure(let e) = r { fail("it did not start: \(e.localizedDescription)", 6) }
}
// (a stuck machine is not waited for for ever: 6 hours)
DispatchQueue.main.asyncAfter(deadline: .now() + 6 * 3600) { fail("it took too long", 7) }
RunLoop.main.run()
