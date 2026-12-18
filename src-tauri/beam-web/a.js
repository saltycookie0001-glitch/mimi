// Phone page of the Mimi transfer: no libraries, no inline script (the page's CSP allows only this file).
const T = {
  en: { get: "A file for you", dl: "Download", note: "This link works once and closes in a few minutes.", send: "Send files to the PC", pick: "Choose files", limit: "Up to 200 MB per file.", done: "sent", fail: "failed", big: "too big", type: "not allowed" },
  ru: { get: "Файл для вас", dl: "Скачать", note: "Ссылка работает один раз и закрывается через несколько минут.", send: "Отправить файлы на ПК", pick: "Выбрать файлы", limit: "До 200 МБ на файл.", done: "отправлено", fail: "ошибка", big: "слишком большой", type: "нельзя" },
};
const L = T[(navigator.language || "en").toLowerCase().startsWith("ru") ? "ru" : "en"];
for (const e of document.querySelectorAll("[data-k]")) e.textContent = L[e.dataset.k] ?? e.textContent;
if (document.body.dataset.mode === "recv") {
  const f = document.getElementById("f"), bar = document.getElementById("bar"), log = document.getElementById("log"), pick = document.getElementById("pick");
  pick.addEventListener("click", () => f.click());
  const send = (file) => new Promise((done) => {
    const li = document.createElement("li");
    li.textContent = file.name;
    log.append(li);
    if (file.size > 200 * 1024 * 1024) { li.className = "bad"; li.textContent += " - " + L.big; return done(); } // the PC would refuse it anyway
    const x = new XMLHttpRequest();
    x.open("PUT", "/" + document.body.dataset.t + "/up");
    x.setRequestHeader("X-Name", encodeURIComponent(file.name));
    x.upload.onprogress = (e) => { bar.hidden = false; bar.max = e.total || 1; bar.value = e.loaded; };
    const end = (ok, why) => { li.className = ok ? "ok" : "bad"; li.textContent += " - " + (ok ? L.done : why); done(); };
    x.onload = () => end(x.status === 201, x.status === 413 ? L.big : x.status === 400 ? L.type : L.fail);
    x.onerror = () => end(false, L.fail);
    x.send(file);
  });
  f.addEventListener("change", async () => {
    pick.disabled = true;
    for (const file of f.files) await send(file);
    bar.hidden = true;
    pick.disabled = false;
    f.value = "";
  });
}
