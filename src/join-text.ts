// Text of the "Join" notice (pure, tested with bun).
import { t } from "./i18n";

const MAX = 30;
export function joinText(label: string): string {
  const name = label.replace(/\s+/g, " ").trim() || t("join.meeting");
  return t("join.soon", { label: name.length > MAX ? name.slice(0, MAX - 1).trimEnd() + "…" : name });
}
