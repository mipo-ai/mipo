import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

function readApp(file) {
  return fs.readFileSync(new URL(`../app/${file}`, import.meta.url), "utf8");
}

test("Plugin & sidecar spawners never inherit raw QProcessEnvironment::systemEnvironment()", () => {
  const sidecarCpp = readApp("sidecarmanager.cpp");
  const standaloneCpp = readApp("appregistry_standalone.cpp");

  assert.doesNotMatch(sidecarCpp, /QProcessEnvironment::systemEnvironment\s*\(/);
  assert.doesNotMatch(standaloneCpp, /QProcessEnvironment::systemEnvironment\s*\(/);
  assert.match(sidecarCpp, /buildSanitizedSubprocessEnv/);
  assert.match(standaloneCpp, /buildSanitizedSubprocessEnv/);
});

test("Sanitized subprocess env helper strips secrets, session creds, and dangerous loader vars", () => {
  const helpersCpp = readApp("appregistry_helpers.cpp");

  assert.match(helpersCpp, /isForbiddenSecretEnvKey/);
  for (const key of [
    "AWS_",
    "MIPO_SESSION",
    "MIPO_LICENSE",
    "SSH_",
    "GITHUB_TOKEN",
    "GH_TOKEN",
    "OPENAI_API_KEY",
    "ANTHROPIC_API_KEY",
  ]) {
    assert.ok(helpersCpp.includes(`"${key}"`), `Expected secret filter for ${key}`);
  }
  assert.match(helpersCpp, /isDangerousLoaderOverrideKey/);
  for (const loaderKey of ["LD_PRELOAD", "DYLD_INSERT_LIBRARIES", "NODE_OPTIONS", "PYTHONSTARTUP"]) {
    assert.ok(helpersCpp.includes(`"${loaderKey}"`), `Expected loader restriction for ${loaderKey}`);
  }
  assert.match(helpersCpp, /kExactAllowlist/);
});

test("5-tier plugin trust model classifies official, verified, declarative, native sidecar, and untrusted", () => {
  const helpersCpp = readApp("appregistry_helpers.cpp");
  const registryCpp = readApp("appregistry.cpp");
  const permsCpp = readApp("appregistry_permissions.cpp");

  for (const tier of [
    "official_signed",
    "verified_publisher",
    "third_party_declarative_only",
    "third_party_native_sidecar",
    "untrusted_unknown",
  ]) {
    assert.ok(helpersCpp.includes(`"${tier}"`), `Missing trust tier ${tier}`);
  }
  assert.match(registryCpp, /classifyPluginTrustTier/);
  assert.match(registryCpp, /trustTier/);
  assert.match(permsCpp, /AppRegistry::pluginTrustTier/);
});

test("Third-party native sidecars require SHA-256 bound user approval and canonical sandbox containment", () => {
  const helpersCpp = readApp("appregistry_helpers.cpp");
  const permsCpp = readApp("appregistry_permissions.cpp");
  const sidecarCpp = readApp("sidecarmanager.cpp");
  const standaloneCpp = readApp("appregistry_standalone.cpp");

  assert.match(helpersCpp, /isPathContainedInDir/);
  assert.match(helpersCpp, /resolveNearestExistingCanonicalPath/);
  assert.match(helpersCpp, /\/\.\.\//);
  assert.match(permsCpp, /sidecarApprovalStatus/);
  assert.match(permsCpp, /approveSidecarBinary/);
  assert.match(permsCpp, /revokeSidecarApproval/);
  assert.match(permsCpp, /isAppDataSubpathSafe/);
  assert.match(permsCpp, /SIDECAR_HASH_MISMATCH/);
  assert.match(permsCpp, /PLUGIN_BINARY_OUTSIDE_SANDBOX/);
  assert.match(sidecarCpp, /sidecarApprovalStatus/);
  assert.match(sidecarCpp, /isPathContainedInDir/);
  assert.match(standaloneCpp, /SIDECAR_APPROVAL_REQUIRED/);
});
