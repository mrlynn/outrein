/** Finding a link to a call in what the person typed. The app checks it again before anything opens (listen/seat.rs). */

export interface CallLink {
  service: "Google Meet" | "Zoom" | "Teams";
  url: string;
}

const SERVICES: { service: CallLink["service"]; at: RegExp }[] = [
  { service: "Google Meet", at: /^https:\/\/meet\.google\.com\/[a-z]{3}-[a-z]{4}-[a-z]{3}(?![\w-])/i },
  { service: "Zoom", at: /^https:\/\/(?:[\w-]+\.)*(?:zoom\.us|zoomgov\.com)\/(?:[jw]|wc|wc\/join)\/\d{9,11}(?!\d)/i },
  { service: "Teams", at: /^https:\/\/teams\.(?:microsoft|live)\.com\/(?:l\/meetup-join|meet)\/[^/\s]/i },
];

export function findCallLink(text: string): CallLink | null {
  for (const [found] of text.matchAll(/https:\/\/[^\s<>"]+/gi)) {
    const url = found.replace(/[).,;:!?\]]+$/, "");
    const service = SERVICES.find((s) => s.at.test(url))?.service;
    if (service) return { service, url };
  }
  return null;
}

/** The message is the link and nothing more than "join this", so sending it means sending Pip. */
export function asksToJoin(text: string, link: CallLink): boolean {
  const rest = text.replace(link.url, " ").trim();
  return !/[a-z0-9]/i.test(rest) || (rest.length <= 80 && /\b(join|attend|sit in|take notes)\b/i.test(rest));
}
