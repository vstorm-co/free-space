import { createContext, useCallback, useContext, useEffect, useState } from "react";
import polish from "../../../../crates/rules/locales/pl.json";
import { type Texts, texts } from "../text";
import { en } from "./en";
import { pl } from "./pl";

/** A new language needs its words, the names used by the rules, and a line here. */
export const LANGUAGES = {
  en: { name: "English", texts: texts(en, {}) },
  pl: { name: "Polski", texts: texts(pl, polish) },
} as const satisfies Record<string, { name: string; texts: Texts }>;

export type Language = keyof typeof LANGUAGES;

const KEY = "language";

export const isLanguage = (value: string | null): value is Language =>
  value !== null && Object.hasOwn(LANGUAGES, value);

/** English until the user picks another one. */
export function useLanguage(): [Language, (next: Language) => void] {
  const [language, setLanguage] = useState<Language>(() => {
    const saved = localStorage.getItem(KEY);
    return isLanguage(saved) ? saved : "en";
  });
  useEffect(() => {
    document.documentElement.lang = language;
  }, [language]);
  const pick = useCallback((next: Language) => {
    localStorage.setItem(KEY, next);
    setLanguage(next);
  }, []);
  return [language, pick];
}

export const TextContext = createContext<Texts>(LANGUAGES.en.texts);
export const useText = () => useContext(TextContext);
