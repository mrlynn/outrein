/** Image attachments for the composer: what is accepted and how it is read. */

export const MAX_IMAGES = 8;
export const MAX_IMAGE_BYTES = 20 * 1024 * 1024;
export const IMAGE_TYPES = ["image/png", "image/jpeg", "image/gif", "image/webp"];

/**
 * Image types the webview can show but models don't take. macOS puts TIFF on
 * the clipboard when you copy from Preview, Keynote or Photos, and iPhone
 * photos are HEIC, so these are turned into PNG before they are attached.
 */
export const CONVERTIBLE_TYPES = ["image/tiff", "image/heic", "image/heif", "image/bmp", "image/avif"];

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

/** Decodes an image the webview can show and re-encodes it as PNG. */
export async function convertToPng(file: File): Promise<File> {
  const bitmap = await createImageBitmap(file);
  try {
    const canvas = document.createElement("canvas");
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("no canvas");
    ctx.drawImage(bitmap, 0, 0);
    const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
    if (!blob) throw new Error("could not encode PNG");
    const name = (file.name || "image").replace(/\.[^.]+$/, "") + ".png";
    return new File([blob], name, { type: "image/png" });
  } finally {
    bitmap.close();
  }
}

/** Makes a file ready to attach: converts types models can't take, or says why it can't be. */
export async function prepareImage(file: File): Promise<File> {
  if (CONVERTIBLE_TYPES.includes(file.type)) {
    try {
      return await convertToPng(file);
    } catch {
      return file; // rejectReason explains it.
    }
  }
  return file;
}

/** Adds files to the current list, keeping the cap. Returns the new list and any problems. */
export async function addImages(current: string[], files: File[]): Promise<{ images: string[]; problems: string[] }> {
  const problems: string[] = [];
  const images = [...current];
  for (const picked of files) {
    const file = await prepareImage(picked);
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
