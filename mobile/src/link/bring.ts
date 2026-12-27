import type { Draft } from "./link";

/** As many as the Mac takes with one message. `MAX_IMAGES` and `MAX_FILES` there. */
export const PICTURES = 8;
export const FILES = 10;
/** `LARGEST` in phone-link/src/proto.rs. */
const LARGEST = 32 * 1024 * 1024;
/** Enough to read a page of small print by, and quick to send over mobile data. */
const SIDE = 2048;

/** Kinds of file with nothing in them Pip can read. The Mac looks closer at the rest. */
const NO = /^(video|audio|font)\/|zip|compressed|officedocument|msword|ms-excel|ms-powerpoint|iwork|epub/;

/** The size a picture is sent in. */
export function fit(width: number, height: number, side = SIDE) {
  const by = Math.min(1, side / Math.max(width, height));
  return { width: Math.max(1, Math.round(width * by)), height: Math.max(1, Math.round(height * by)) };
}

/** Upright, not too large, and without the place it was taken. */
async function smaller(file: File): Promise<Blob> {
  const url = URL.createObjectURL(file);
  try {
    const img = new Image();
    img.src = url;
    await img.decode();
    const canvas = document.createElement("canvas");
    Object.assign(canvas, fit(img.naturalWidth, img.naturalHeight));
    const ctx = canvas.getContext("2d")!;
    // A JPEG has no see-through parts, and would make them black.
    ctx.fillStyle = "#fff";
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
    const blob = await new Promise<Blob | null>((done) => canvas.toBlob(done, "image/jpeg", 0.85));
    if (!blob) throw new Error("no picture");
    return blob;
  } finally {
    URL.revokeObjectURL(url);
  }
}

/** Adds what the person picked. `problem` says what was left out, if anything was. */
export async function gather(have: Draft[], picked: File[], shrink = smaller): Promise<{ drafts: Draft[]; problem: string }> {
  const drafts = [...have];
  let problem = "";
  for (const file of picked) {
    const picture = file.type.startsWith("image/") && file.type !== "image/svg+xml";
    const room = picture ? PICTURES : FILES;
    if (drafts.filter((d) => d.picture === picture).length >= room) problem = `Pip takes ${room} ${picture ? "photos" : "files"} at a time.`;
    else if (NO.test(file.type)) problem = `Pip can’t read ${file.name}. Photos, PDFs and text work.`;
    else if (!picture && file.size > LARGEST) problem = `${file.name} is over 32 MB.`;
    else {
      try {
        const blob = picture ? await shrink(file) : file;
        drafts.push({ id: crypto.randomUUID(), name: picture ? "Photo" : file.name, picture, blob, url: picture ? URL.createObjectURL(blob) : undefined });
      } catch {
        problem = `${file.name} couldn’t be opened.`;
      }
    }
  }
  return { drafts, problem };
}
