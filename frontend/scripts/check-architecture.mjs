import { readdir, readFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../src");
const violations = [];

async function sourceFiles(directory) {
  const entries = await readdir(directory, { withFileTypes: true });
  const nested = await Promise.all(entries.map(async (entry) => {
    const target = path.join(directory, entry.name);
    if (entry.isDirectory()) return sourceFiles(target);
    return /\.(?:ts|tsx)$/.test(entry.name) ? [target] : [];
  }));
  return nested.flat();
}

function resolveImport(source, specifier) {
  if (specifier.startsWith("@/")) return path.resolve(root, specifier.slice(2));
  if (specifier.startsWith(".")) return path.resolve(path.dirname(source), specifier);
  return null;
}

function belongsTo(target, section) {
  return target === path.join(root, section) || target.startsWith(path.join(root, section) + path.sep);
}

for (const source of await sourceFiles(root)) {
  const relativeSource = path.relative(root, source);
  const section = relativeSource.split(path.sep)[0];
  if (section !== "shared" && section !== "features") continue;
  const sourceText = await readFile(source, "utf8");
  const imports = [...sourceText.matchAll(/(?:from\s*|import\s*\()\s*["']([^"']+)["']/g)];

  for (const match of imports) {
    const specifier = match[1];
    const target = resolveImport(source, specifier);
    if (!target) continue;

    if (section === "shared" && (belongsTo(target, "app") || belongsTo(target, "features"))) {
      violations.push(`${relativeSource} imports ${specifier}; shared cannot depend on app or features`);
    }

    if (section === "features") {
      const owner = relativeSource.split(path.sep)[1];
      if (
        belongsTo(target, "app") ||
        belongsTo(target, "pages") ||
        belongsTo(target, "layouts") ||
        belongsTo(target, "components") ||
        belongsTo(target, "context") ||
        belongsTo(target, "hooks") ||
        belongsTo(target, "lib")
      ) {
        violations.push(`${relativeSource} imports ${specifier}; feature code must depend on shared/domain contracts`);
      } else if (belongsTo(target, "features")) {
        const targetRelative = path.relative(root, target);
        const targetOwner = targetRelative.split(path.sep)[1];
        if (targetOwner !== owner) {
          violations.push(`${relativeSource} imports ${specifier}; features cannot depend on other features`);
        }
      }
    }
  }
}

if (violations.length) {
  console.error("Frontend architecture violations:\n" + violations.map((item) => `- ${item}`).join("\n"));
  process.exitCode = 1;
} else {
  console.log("Frontend dependency boundaries are valid.");
}
