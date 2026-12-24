export const GALLERY_INDEX_URL =
  "https://raw.githubusercontent.com/mrlynn/outrein/main/gallery/index.json";

export const GALLERY_NEW_FILE_URL = "https://github.com/mrlynn/outrein/new/main/gallery";
export const GALLERY_PR_URL = "https://github.com/mrlynn/outrein/compare";
export const GALLERY_FOLDER_URL = "https://github.com/mrlynn/outrein/tree/main/gallery";

export interface GalleryEntry {
  id: string;
  name: string;
  icon: string;
  promise: string;
  duration: string;
  stageCount: number;
  tools: string[];
  privacy: string;
  author: string;
  version: string;
  sha256: string;
  updated: string;
  file: string;
}

export interface GalleryIndex {
  version: number;
  updated: string;
  recipes: GalleryEntry[];
}

export interface GalleryFetch {
  index: GalleryIndex;
  fromCache: boolean;
  offline: boolean;
  note?: string | null;
}

export function galleryMatches(entry: GalleryEntry, query: string): boolean {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  return [entry.name, entry.promise, entry.author, entry.privacy, ...entry.tools]
    .join(" ")
    .toLowerCase()
    .includes(q);
}

export function alreadyAdded(entry: GalleryEntry, ownedIds: Iterable<string>): boolean {
  const ids = ownedIds instanceof Set ? ownedIds : new Set(ownedIds);
  return ids.has(entry.id);
}
