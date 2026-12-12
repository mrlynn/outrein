import raw from "../../src-tauri/lessons/pack.json";
import type { LessonPack } from "../api";

/** The same pack the Rust core ships. Preview and tests read it without a command. */
export const BUILTIN_PACK = raw as LessonPack;
