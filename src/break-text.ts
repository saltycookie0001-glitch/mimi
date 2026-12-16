// Words of the 20-20-20 break reminder (pure, tested with bun).
import { t } from "./i18n";
export const BREAK_SECS = 20;
export const doneText = () => t("break.done");
/** The notice while the owner looks away: one second less each tick. */
export const breakText = (left: number) => t("break.look", { n: Math.max(0, Math.ceil(left)) });
