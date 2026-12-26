"""The installer for macOS (its own code, from a copy of
https://github.com/jgm240/megabyte-mac-installer) puts Megabyte's ZIP on a
pretended disk of a Mac, a loop device. For tests/apple-image.sh:

    apple-image.py INSTALLER ZIP DATA.json LOOP FIRST-SECTOR SIZE FOLDER
"""
import builtins, json, os, subprocess, sys, time, types

src, package, data, loop, first, size, folder = sys.argv[1:]
sys.argv = sys.argv[:1]
sys.path.insert(0, os.path.join(src, "src"))
import osinstall

real_open, real_run = builtins.open, subprocess.run
KINDS = {"%EFI%": "C12A7328-F81F-11D2-BA4B-00A0C93EC93B", "%Linux%": "0FC63DAF-8483-4772-8E79-3D69D8477DE4"}


def run(*a):
    return real_run(a, check=True, capture_output=True, text=True).stdout.strip()


class Disk:
    """What the installer asks diskutil for, on Linux."""
    at, parts, mounts = int(first), [], {}

    def addPartition(self, prev, kind, fmt, size):
        real_run(["sfdisk", "-q", "--append", "--no-reread", "--no-tell-kernel", loop], input="start=%d, size=%d, type=%s\n" % (self.at, size // 4096, KINDS[kind]), check=True, text=True)
        self.at += size // 4096
        t = json.loads(run("sfdisk", "--json", loop))["partitiontable"]["partitions"][-1]
        n = t["node"].rsplit("p", 1)[1]
        # (Linux may have seen it already; it has to be there, and of that size)
        real_run(["partx", "--add", "--nr", n, loop], capture_output=True)
        for _ in range(50):
            if os.path.exists(t["node"]) and int(run("blockdev", "--getsize64", t["node"])) == size:
                break
            time.sleep(0.1)
        else:
            sys.exit("the partition %s did not appear" % t["node"])
        p = types.SimpleNamespace(name=os.path.basename(t["node"]), uuid=t["uuid"], size=size)
        self.parts.append(p)
        return p

    def mount(self, name):
        if name not in self.mounts:
            self.mounts[name] = os.path.join(folder, "mnt-" + name)
            os.makedirs(self.mounts[name])
            run("mount", "/dev/" + name, self.mounts[name])
        return self.mounts[name]


def pretended_run(a, **k):
    assert a[0] == "newfs_msdos"
    return run("mkfs.vfat", "-F", "32", "-n", a[a.index("-v") + 1], a[-1].replace("/dev/r", "/dev/"))


osinstall.open = lambda p, *a, **k: real_open(p.replace("/dev/r", "/dev/") if isinstance(p, str) else p, *a, **k)
osinstall.subprocess = types.SimpleNamespace(run=pretended_run, PIPE=None)
template = dict(json.load(real_open(data))["os_list"][0], package=os.path.abspath(package))
os.environ["REPO_BASE"] = ""
disk = Disk()
ins = osinstall.OSInstaller(disk, {}, template)
ins.load_package = lambda: setattr(ins, "pkg", osinstall.zipfile.ZipFile(package))
ins.load_package()
ins.partition_disk("disk0s3", int(size))
fw = os.path.join(folder, "fw")
os.makedirs(fw)
real_open(os.path.join(fw, "firmware.cpio"), "w").close()
ins.firmware_package = types.SimpleNamespace(path=fw)
os.makedirs(os.path.join(folder, "boot"))
with real_open(os.path.join(folder, "boot", "m1n1.bin"), "wb") as f:
    f.write(b"first stage")
os.chdir(folder)
ins.install(types.SimpleNamespace(icon_path=os.path.join(folder, "icon.icns"), boot_obj_path=os.path.join(folder, "boot.bin")))
for m in disk.mounts.values():
    run("umount", m)
print("\ninstalled:", *(p.name for p in disk.parts))
