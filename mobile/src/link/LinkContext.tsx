import { createContext, useContext, useSyncExternalStore } from "react";
import type { Link, Snapshot } from "./link";

export const LinkContext = createContext<Link | null>(null);

export function useLink(): Link {
  const link = useContext(LinkContext);
  if (!link) throw new Error("LinkContext is missing");
  return link;
}

export function useMac(): Snapshot {
  const link = useLink();
  return useSyncExternalStore(link.subscribe, link.get);
}
