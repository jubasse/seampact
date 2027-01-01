// The table a line of a TOML file opens, for the stamps that edit a manifest line by line and so keep its comments.
const TABLE_HEADER = /^\s*\[\[?([^\]]+)\]\]?\s*(?:#.*)?$/;

/** The name in a `[table]` or `[[table]]` line, undefined for any other line. */
export function openedTomlTable(line: string): string | undefined {
  return TABLE_HEADER.exec(line)?.[1]?.trim();
}
