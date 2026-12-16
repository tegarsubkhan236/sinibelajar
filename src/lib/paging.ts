// Pure paging helpers (pages are 0-based). No imports: node --test loads this file directly.

export const PAGE_SIZE = 5;

export function pageCount(total: number, size: number = PAGE_SIZE): number {
  return Math.max(1, Math.ceil(total / size));
}

export function clampPage(page: number, total: number, size: number = PAGE_SIZE): number {
  return Math.min(Math.max(0, page), pageCount(total, size) - 1);
}

export function pageSlice<T>(items: T[], page: number, size: number = PAGE_SIZE): T[] {
  const p = clampPage(page, items.length, size);
  return items.slice(p * size, p * size + size);
}

/** The page that holds the item at `index`; the first page when there is none (-1). */
export function pageOfIndex(index: number, size: number = PAGE_SIZE): number {
  return index < 0 ? 0 : Math.floor(index / size);
}
