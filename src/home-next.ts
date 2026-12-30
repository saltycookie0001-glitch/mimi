// The "Next alarm" card on the main menu: the alarm name, when, and an LED countdown (hours : minutes left, or days from 100 hours).
import { clock, homeCountdown, minutesLeft, whenText, type Alarm } from "./alarm-util";
import { led } from "./led";
import { t } from "./i18n";

const card = document.querySelector<HTMLElement>("#home-upnext")!, title = card.querySelector<HTMLElement>("#hn-t")!, when = card.querySelector<HTMLElement>("#hn-w")!, win = card.querySelector<HTMLElement>("#hn-led")!, cap = card.querySelector<HTMLElement>(".hn-cap")!;

export function paint(a: Alarm | undefined) {
  const was = card.hidden;
  card.hidden = !a;
  if (a) {
    title.textContent = a.label;
    when.textContent = [whenText(a), clock(a.at)].filter(Boolean).join(" · ");
    const c = homeCountdown(minutesLeft(a.at));
    led(win, c.text);
    const key = c.days ? "home.d_left" : "home.hm_left";
    cap.dataset.i18n = key;
    cap.textContent = t(key);
    card.setAttribute("aria-label", `${t("alarm.next")}: ${clock(a.at)} ${a.label}, ${c.text} ${cap.textContent}`); // the LED dots alone read as "1109"
  }
  if (was !== card.hidden) window.dispatchEvent(new Event("mimi-home-size")); // main.ts sizes the island again
}

/** Menu height: top bar 56, the card 88 + 8, tile rows of 72 with 8 between, bottom 16. Three rows or more: the tiles are 64 tall (home.css [data-rows]), so the 380 window still holds the card. */
export const rowH = (rows: number) => (rows >= 3 ? 72 : 80);
export const height = (rows: number) => 56 + (card.hidden ? 0 : 96) + rows * rowH(rows) - 8 + 16;
