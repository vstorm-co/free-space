import { useCallback, useEffect, useState } from "react";

type Theme = "light" | "dark";
const KEY = "theme";

function saved(): Theme | null {
  const value = localStorage.getItem(KEY);
  return value === "light" || value === "dark" ? value : null;
}

/** Follows the system until the user picks a side. */
export function useTheme(): [Theme, () => void] {
  const [picked, setPicked] = useState(saved);
  const [system, setSystem] = useState<Theme>(() =>
    window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light",
  );
  const theme = picked ?? system;

  useEffect(() => {
    const query = window.matchMedia("(prefers-color-scheme: dark)");
    const update = () => setSystem(query.matches ? "dark" : "light");
    query.addEventListener("change", update);
    return () => query.removeEventListener("change", update);
  }, []);

  useEffect(() => {
    document.documentElement.classList.toggle("dark", theme === "dark");
  }, [theme]);

  const flip = useCallback(() => {
    const next = theme === "dark" ? "light" : "dark";
    localStorage.setItem(KEY, next);
    setPicked(next);
  }, [theme]);
  return [theme, flip];
}
