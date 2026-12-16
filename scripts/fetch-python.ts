// Puts the official embeddable Python into src-tauri/python (bundled with Mimi, git-ignored), so
// the file converter works with no Python install. Runs before `tauri dev` and `tauri build`.
// Checks: the pinned SHA-256 of the download, and the Python Software Foundation's signature.
import { existsSync, mkdirSync, rmSync } from "node:fs";
import { join } from "node:path";

const VERSION = "3.15.3";
const SHA256 = "7a81e95e5d28752c0a22b3eb6511738ce22749c78d58785bcd41678477b1be50";
const URL = `https://www.python.org/ftp/python/${VERSION}/python-${VERSION}-embed-amd64.zip`;
const dir = join(import.meta.dir, "..", "src-tauri", "python");
const stamp = join(dir, `.version-${VERSION}`);

if (existsSync(stamp)) process.exit(0);
console.log(`fetch-python: downloading Python ${VERSION} (embeddable)…`);
const res = await fetch(URL);
if (!res.ok) throw new Error(`fetch-python: HTTP ${res.status} for ${URL}`);
const zip = new Uint8Array(await res.arrayBuffer());
const hash = new Bun.CryptoHasher("sha256").update(zip).digest("hex");
if (hash !== SHA256) throw new Error(`fetch-python: SHA-256 mismatch (${hash}); refusing to use it`);

rmSync(dir, { recursive: true, force: true });
mkdirSync(dir, { recursive: true });
const zipPath = join(dir, "python.zip.tmp");
await Bun.write(zipPath, zip);
const run = (cmd: string[]) => {
  const p = Bun.spawnSync(cmd, { stdout: "pipe", stderr: "pipe" });
  if (p.exitCode !== 0) throw new Error(`fetch-python: ${cmd[0]} failed: ${p.stderr.toString()}`);
  return p.stdout.toString().trim();
};
// Windows' own tar (10+) reads zip files; a Git tar on PATH would read "C:" as a host name.
run([join(process.env.SystemRoot ?? "C:\\Windows", "System32", "tar.exe"), "-xf", zipPath, "-C", dir]);
rmSync(zipPath);
const sig = run(["powershell", "-NoProfile", "-Command",
  `$s = Get-AuthenticodeSignature '${join(dir, "python.exe")}'; "$($s.Status)|$($s.SignerCertificate.Subject)"`]);
if (!sig.startsWith("Valid|CN=Python Software Foundation")) {
  rmSync(dir, { recursive: true, force: true });
  throw new Error(`fetch-python: bad signature on python.exe: ${sig}`);
}
await Bun.write(stamp, `${VERSION}\n`);
console.log(`fetch-python: Python ${VERSION} ready in src-tauri/python (signature: Python Software Foundation)`);
