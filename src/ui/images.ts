/** Image attachments for the composer: what is accepted and how it is read. */

export const MAX_IMAGES = 8;
export const MAX_IMAGE_BYTES = 20 * 1024 * 1024;
export const IMAGE_TYPES = ["image/png", "image/jpeg", "image/gif", "image/webp"];

/** Why a file was not attached, or null when it is fine. */
export function rejectReason(file: Pick<File, "name" | "type" | "size">): string | null {
  if (!IMAGE_TYPES.includes(file.type)) return `${file.name || "That file"} is not a PNG, JPEG, GIF or WebP image.`;
  if (file.size > MAX_IMAGE_BYTES) return `${file.name || "That image"} is over 20 MB.`;
  return null;
}

export function readAsDataUrl(file: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(reader.error ?? new Error("could not read the image"));
    reader.readAsDataURL(file);
  });
}

/** Saved messages hold bare base64. The browser needs a data URL to show it. */
export function toDataUrl(image: string): string {
  if (image.startsWith("data:")) return image;
  const mime = image.startsWith("/9j/")
    ? "image/jpeg"
    : image.startsWith("R0lGOD")
      ? "image/gif"
      : image.startsWith("UklGR")
        ? "image/webp"
        : "image/png";
  return `data:${mime};base64,${image}`;
}

/** Image files from a paste or a drop. Text and other files are left alone. */
export function imageFiles(list: DataTransfer | null): File[] {
  if (!list) return [];
  const fromItems = Array.from(list.items ?? [])
    .filter((item) => item.kind === "file")
    .map((item) => item.getAsFile())
    .filter((file): file is File => !!file);
  const files = fromItems.length ? fromItems : Array.from(list.files ?? []);
  return files.filter((file) => file.type.startsWith("image/"));
}

/** Adds files to the current list, keeping the cap. Returns the new list and any problems. */
export async function addImages(current: string[], files: File[]): Promise<{ images: string[]; problems: string[] }> {
  const problems: string[] = [];
  const images = [...current];
  for (const file of files) {
    const reason = rejectReason(file);
    if (reason) {
      problems.push(reason);
      continue;
    }
    if (images.length >= MAX_IMAGES) {
      problems.push(`A message can carry at most ${MAX_IMAGES} images.`);
      break;
    }
    images.push(await readAsDataUrl(file));
  }
  return { images, problems };
}
