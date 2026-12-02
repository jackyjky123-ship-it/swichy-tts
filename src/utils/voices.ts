import type { Language, VoiceInfo } from "../api/types";

const KHMER_PRIORITY = ["km-KH-SreymomNeural", "km-KH-PisethNeural"];
const ENGLISH_PRIORITY = ["en-US-AriaNeural", "en-US-GuyNeural", "en-GB-SoniaNeural", "en-GB-RyanNeural"];

function sortWithPriority(list: VoiceInfo[], priorityIds: string[]): VoiceInfo[] {
  return [...list].sort((a, b) => {
    const ia = priorityIds.indexOf(a.id);
    const ib = priorityIds.indexOf(b.id);
    if (ia !== -1 && ib !== -1) return ia - ib;
    if (ia !== -1) return -1;
    if (ib !== -1) return 1;
    return a.name.localeCompare(b.name);
  });
}

export function filterEdgeVoicesForLanguage(
  voices: VoiceInfo[],
  lang: Language
): VoiceInfo[] {
  const edgeAll = voices.filter((v) => v.provider === "edge");
  if (edgeAll.length === 0) return [];

  if (lang === "khmer") {
    const km = edgeAll.filter((v) => v.locale.toLowerCase().startsWith("km"));
    return km.length > 0 ? sortWithPriority(km, KHMER_PRIORITY) : edgeAll;
  }

  if (lang === "mixed") {
    const km = edgeAll.filter((v) => v.locale.toLowerCase().startsWith("km"));
    const multi = edgeAll.filter(
      (v) =>
        !v.locale.toLowerCase().startsWith("km") &&
        v.id.toLowerCase().includes("multilingual")
    );
    const combined = [...sortWithPriority(km, KHMER_PRIORITY), ...multi];
    return combined.length > 0 ? combined : edgeAll;
  }

  const en = edgeAll.filter((v) => v.locale.toLowerCase().startsWith("en"));
  return en.length > 0 ? sortWithPriority(en, ENGLISH_PRIORITY) : edgeAll;
}
