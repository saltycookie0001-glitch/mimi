// Words and step logic of the first-start tour (pure, tested with bun).
import { t } from "./i18n";
export const tips = () => [t("tour.tip1"), t("tour.tip2"), t("tour.tip3")];

/** The step after `step`, or null after the last one. */
export const nextStep = (step: number, total: number): number | null => (step + 1 < total ? step + 1 : null);
