function escapeRegex(value: string): string {
  return value.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

function normalizeSpaces(value: string): string {
  return value.replace(/\s+/g, ' ').trim();
}

/**
 * Checks whether `label` (single or multi-word, e.g. "Flip Reset") is already present
 * in `title` on whitespace boundaries (case-insensitive).
 */
export function hasKeywordInTitle(title: string, label: string): boolean {
  const cleanLabel = normalizeSpaces(label);
  const cleanTitle = normalizeSpaces(title);
  if (!cleanLabel || !cleanTitle) return false;
  const pattern = new RegExp(`(^|\\s)${escapeRegex(cleanLabel)}(?=\\s|$)`, 'i');
  return pattern.test(cleanTitle);
}

/**
 * Toggles `label` inside `title`:
 * - If already present: removes all occurrences cleanly and normalizes spaces.
 * - If absent: appends separated by a single space (no double spaces).
 */
export function toggleKeywordInTitle(title: string, label: string): string {
  const cleanLabel = normalizeSpaces(label);
  const cleanTitle = normalizeSpaces(title);
  if (!cleanLabel) return cleanTitle;

  if (hasKeywordInTitle(cleanTitle, cleanLabel)) {
    const removePattern = new RegExp(`(^|\\s)${escapeRegex(cleanLabel)}(?=\\s|$)`, 'gi');
    return normalizeSpaces(cleanTitle.replace(removePattern, ' '));
  }

  if (!cleanTitle) return cleanLabel;
  return `${cleanTitle} ${cleanLabel}`;
}

/**
 * Appends `label` to `title` if not already present (idempotent, used for bulk apply).
 */
export function appendKeywordToTitle(title: string, label: string): string {
  const cleanLabel = normalizeSpaces(label);
  const cleanTitle = normalizeSpaces(title);
  if (!cleanLabel) return cleanTitle;
  if (hasKeywordInTitle(cleanTitle, cleanLabel)) return cleanTitle;
  if (!cleanTitle) return cleanLabel;
  return `${cleanTitle} ${cleanLabel}`;
}
