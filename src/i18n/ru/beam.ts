import type { enBeam } from "../en/beam";

// ponytail: .few/.many exist only in Russian (same pattern as ru/b.ts); the English keys still check the table.
const table = {
  "beam.to_phone": "Телефон",
  "beam.from_phone": "С телефона",
  "beam.scan": "Наведи камеру телефона",
  "beam.lan_only": "Только та же сеть Wi-Fi. Ссылка не зашифрована",
  "beam.stop": "Стоп",
  "beam.close": "Закрыть",
  "beam.copy_link": "Копировать ссылку",
  "beam.link_copied": "Ссылка скопирована",
  "beam.waiting": "Жду твой телефон",
  "beam.connected": "Телефон подключён",
  "beam.sent": "Отправлено",
  "beam.closed": "Ссылка закрыта",
  "beam.received.one": "Получен {n} файл",
  "beam.received.other": "Получено {n} файла",
  "beam.sending": "Отправляю {name}",
  "beam.receiving": "Готов принимать файлы",
  "beam.closes_in": "Закроется через {time}",
  "beam.no_wifi": "Wi-Fi не найден",
  "beam.pick": "Выбери сеть, к которой подключён телефон",
  "beam.firewall": "Пока тихо? Разреши Mimi в брандмауэре Windows для частных сетей",
  "beam.desk_note": "Файлы также попадают на Рабочий стол",
  "beam.desk_saved": "Сохранено на Рабочий стол",
  "beam.desk_fail": "Не удалось сохранить на Рабочий стол",
  "beam.drop": "Брось файл, чтобы отправить на телефон",
  "beam.received.few": "Получено {n} файла",
  "beam.received.many": "Получено {n} файлов",
};
export const ruBeam: Record<keyof typeof enBeam, string> = table;
