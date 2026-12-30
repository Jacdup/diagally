import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../", import.meta.url));
const repository = process.env.GITHUB_REPOSITORY || "Jacdup/diagally";

function notices(revision) {
  const source = revision
    ? `https://github.com/${repository}/tree/${revision}\n`
    : "Local source folder. Git revision unavailable.\n";
  return {
    LICENSE: readFileSync(join(root, "LICENSE")),
    "NOTICE.md": readFileSync(join(root, "NOTICE.md")),
    "SOURCE.txt": Buffer.from(source),
  };
}

export function prepare(directory, revision) {
  mkdirSync(directory, { recursive: true });
  for (const [name, contents] of Object.entries(notices(revision))) {
    writeFileSync(join(directory, name), contents);
  }
}

export function verify(directory, revision) {
  for (const [name, contents] of Object.entries(notices(revision))) {
    if (!readFileSync(join(directory, name)).equals(contents)) {
      throw new Error(`Packaged ${name} differs from the source checkout`);
    }
  }
}

function sourceRevision() {
  if (!existsSync(join(root, ".git"))) return undefined;
  const git = (...args) => execFileSync("git", args, { cwd: root, encoding: "utf8" }).trim();
  if (git("status", "--porcelain=v1", "--untracked-files=all")) {
    throw new Error("Packaging requires a clean checkout. Check git status for local changes.");
  }
  return git("rev-parse", "HEAD");
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [action, directory] = process.argv.slice(2);
  const revision = sourceRevision();
  if (process.env.GITHUB_ACTIONS && (!revision || revision !== process.env.GITHUB_SHA)) {
    throw new Error("The checkout must match the workflow revision");
  }
  if (action === "prepare") prepare(directory, revision);
  else if (action === "verify") verify(directory, revision);
  else throw new Error("Expected prepare or verify and a package directory");
}
