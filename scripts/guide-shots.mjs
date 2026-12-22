// Capture the user guide's screenshots (docs/images/guide/) in both themes and
// both documentation languages (zh-CN and en-US) from the quick build and one
// frozen sample desktop, the README's. The window is 1280 x 800 at the
// display's scale; the steps are in scripts/lib/guide-shots.mjs.
//
//   node scripts/guide-shots.mjs [--language zh-CN|en-US] [--no-build] [--executable PATH] [--probe PATH]
import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { guideFixture, guideStepsFor } from "./lib/guide-shots.mjs";
import { previewFixture } from "./lib/readme-fixture.mjs";

process.chdir(resolve(import.meta.dirname, ".."));
const argv = process.argv.slice(2);
const noBuild = argv.includes("--no-build");
const langIndex = argv.indexOf("--language");
const option = (name, fallback) => argv.includes(name) ? argv[argv.indexOf(name) + 1] : fallback;
const executable = option("--executable", "target/quick/moontask.exe");
const probe = option("--probe", null);
const requestedLanguage = langIndex !== -1 ? argv[langIndex + 1] : null;
const languages = requestedLanguage
  ? [{ code: requestedLanguage, suffix: requestedLanguage === "en-US" ? "-en" : "" }]
  : [
      { code: "zh-CN", suffix: "" },
      { code: "en-US", suffix: "-en" },
    ];

function run(program, args, env = {}) {
  const result = spawnSync(program, args, { stdio: "inherit", windowsHide: true, env: { ...process.env, ...env } });
  if (result.error) throw result.error;
  if (result.status !== 0) process.exit(result.status ?? 1);
}
if (!noBuild) {
  run(process.execPath, ["scripts/build.mjs", "--quick"]);
  run("cargo", ["build", "--locked", "--release", "-p", "argus-window-probe", "--features", "capture"]);
}
const batch = `guide-${Date.now()}`;
const inputs = resolve("target/native-validation", batch);
mkdirSync(inputs, { recursive: true });
const captures = [];
for (const { code, suffix } of languages) {
  const fixture = resolve(inputs, `fixture-${code}.json`);
  const steps = resolve(inputs, `steps-${code}.json`);
  writeFileSync(fixture, JSON.stringify(guideFixture(previewFixture(code))));
  writeFileSync(steps, JSON.stringify(guideStepsFor(code), null, 2));
  for (const theme of ["light", "dark"]) {
    // The window wears FoolMoon's look. The pictures show a light and a dark one of its own, not the one of whoever takes them.
    const shared = resolve(inputs, `shared-${theme}`);
    mkdirSync(shared, { recursive: true });
    const base = theme === "light" ? "new" : "blood";
    writeFileSync(resolve(shared, "theme.json"), JSON.stringify({ schema: 2, base, choice: { base, material: theme === "light" ? "ceramic" : "moonstone" } }));
    const label = `${batch}-${code.toLowerCase()}-${theme}`;
    run(process.execPath, [
      "scripts/ui-shots.mjs", label, steps,
      "--executable", executable,
      ...(probe ? ["--probe", probe] : []),
      "--fixture", fixture,
      "--theme", theme,
      "--language", code,
    ], { FOOLMOON_SHARED: shared });
    const output = resolve("target/native-validation", label);
    for (const name of JSON.parse(readFileSync(resolve(output, "results.json"), "utf8")).captures)
      captures.push([resolve(output, name), `docs/images/guide/${name.replace(/\.png$/, "")}${suffix}-${theme}.png`]);
  }
}
mkdirSync("docs/images/guide", { recursive: true });
for (const [capture, destination] of captures) copyFileSync(capture, destination);
