// The Go side of the stamp: the `Version` constant of the module, which its generated code is checked against. The
// module itself has no version field: its tag gives the version.
import { lineVersionEdit, type VersionEdit } from "./version-edit.ts";

const GO_VERSION_FILE = "go/seampact/version.go";
const VERSION_CONSTANT = /^(const Version = ")([^"]*)(")$/m;

export function goVersionEdit(root: string, version: string): VersionEdit {
  return lineVersionEdit(root, GO_VERSION_FILE, VERSION_CONSTANT, version, "Version");
}
