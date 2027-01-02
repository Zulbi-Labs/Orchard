// Guards rights, data: a concurrent save keeps both edits or refuses the change
import { spawnSync } from "node:child_process";

const { error, signal, status } = spawnSync("python3", ["-B", "check.py"], { cwd: import.meta.dirname, stdio: "inherit" });
if (error) throw error;
if (signal) process.kill(process.pid, signal);
else process.exitCode = status;
