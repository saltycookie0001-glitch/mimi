# Azerbaijani glossary for Mimi (Latin script)

One term for one meaning. Every string in this folder follows it. The owner reviews it first (see az-review.html on the Desktop).

## Style rules

| Rule | Detail |
|---|---|
| Address | Polite "siz" in sentences and instructions: "Kopyalayın", "Açın", "Yapışdırın". |
| Buttons and chips | Short imperative stem, as in the Windows interface: "Ləğv et", "Yadda saxla", "Sil", "Qoşul", "Kopyala". |
| Numbers | A noun after a number stays singular: "3 görüş", "5 dəq", "12 gün ardıcıl". The .one and .other plural forms read the same. |
| Placeholders | No suffix, hyphen or apostrophe after `{name}`, `{n}`, `{time}`, `{host}`. Vowel harmony cannot be known. Rephrase instead: "Növbəti: {title}", "{t} sonra", "Versiya {v} hazırdır". A test checks it. |
| Brands | Mimi, Spotify, Google, Outlook, iCloud, Windows, GitHub, Proton, Fastmail, Wi-Fi stay as written. Suffix on "Mimi" is written together ("Mimiyə sual"); it ends in the front vowel i, so "-yə", "-nin", "-ni". Avoid suffixes on the other brands (rephrase). |
| Letters | ə Ə ğ Ğ ı I (dotless) i İ (dotted) ö ü ç ş. Upper case uses the locale: i becomes İ, ı becomes I. |
| Time | 24-hour clock. Short units: dəq (minute), saat (hour), gün (day), san (second). |
| Not Turkish | Not "ayarlar, takvim, toplantı, dosya, müzik, kaydet, iptal, bildirim". A test lists the banned forms. |

## Terms

| English | Azerbaijani | Note |
|---|---|---|
| Settings | Parametrlər | Same word as the Windows interface in Azerbaijani. |
| Alarm (the feature, tile, panel) | Zəngli saat | A single alarm in a sentence, list or chip: "zəng". The parser default label stays "Zəngli saat". |
| Alarms (list) | Zəngli saatlar | |
| Timer | Taymer | |
| Snooze | Təxirə sal | |
| Slide to stop | Dayandırmaq üçün sürüşdürün | |
| Meeting | Görüş | Not "toplantı". |
| Event (calendar) | Tədbir | Google Təqvim uses it; "hadisə" means "incident". "Görüş" is a meeting with people; "tədbir" is the calendar entry. |
| Calendar | Təqvim | "Google Calendar" is written "Google Təqvim". |
| Notification | Bildiriş | Not used in the UI text now. |
| Music | Musiqi | |
| Song | Mahnı | |
| Playlist(s) | Pleylist(lər) | |
| Up next | Sıradakı | |
| Devices | Cihazlar | |
| Like (a song) | Bəyən | "Liked Songs" is "Bəyənilən mahnılar". |
| Shuffle / Repeat | Qarışdır / Təkrarla | |
| Convert (tile, tool) | Çevir | Verb tile, like "Soruş". Shorter and native; noun "çevirmə" ("Çevirmə alınmadı"). Not "Konvertor". |
| File / Folder | Fayl / Qovluq | |
| Shelf | Rəf | |
| Note | Qeyd | |
| Weather | Hava | |
| Colour picker | Rəng seçici | |
| Clipboard | Mübadilə buferi | |
| Link | Keçid | "link" is also spoken; the UI uses "keçid" everywhere (Google and Windows wording). |
| Address | Ünvan | |
| Key (API key) | Açar | |
| Connect / Connected | Qoşul / Qoşulub | |
| Disconnect | Əlaqəni kəs | Windows wording. Not "Ayır" (it means "separate"). "Connection" is always "əlaqə": "əlaqə yoxdur", "Təqvimlə əlaqə kəsildi". Not "bağlantı". |
| Cancel | Ləğv et | |
| Save / Saved | Yadda saxla / Yadda saxlanıldı | |
| Delete / Remove | Sil | |
| Copy / Copied | Kopyala / Kopyalandı | |
| Paste | Yapışdır | |
| Open / Close | Aç / Bağla | |
| Back / Next / Previous | Geri / Növbəti / Əvvəlki | |
| Skip | Keç | |
| Clear | Təmizlə | |
| Reset | Sıfırla | |
| Show / Hide | Göstər / Gizlət | |
| Add | Əlavə et | |
| Change | Dəyiş | |
| Check | Yoxla | |
| Search | Axtar | |
| Set (a value) | Təyin et | |
| Set up | Tənzimlə | "Install" is "Quraşdır". |
| Update (verb / noun) | Yenilə / Yeniləmə | |
| Version | Versiya | |
| Language / Auto | Dil / Avtomatik | |
| Volume | Səs | |
| Greeting voice | Səsli salamlama | |
| Start with Windows | Windows ilə başlat | |
| Focus (timer) | Fokus | |
| Streak | Seriya | |
| Break reminder | Fasilə xatırlatması | |
| Tour | Qısa tur | "Tanışlıq" also means "dating"; bare "Tur" can mean a "round". Sub-label: "Üç məsləhət". |
| Birthday | Ad günü | |
| Eye colour | Göz rəngi | |
| Mint / Sky / Rose / Amber / Lilac / White | Nanə / Səma / Çəhrayı / Kəhrəba / Bənövşəyi / Ağ | |
| Desktop (Windows) | İş masası | Not "masaüstü". |
| Phone | Telefon | |
| Download / Upload (network) | Endirmə / Yükləmə | |
| Memory (RAM) | Yaddaş | CPU, GPU, RAM stay Latin. |
| Internet / online | İnternet / onlayn | |
| Today / Tomorrow | Bu gün / Sabah | |
| Every day / Weekdays / Once | Hər gün / İş günləri / Bir dəfə | |
| Weekday short forms (Sun to Sat) | Baz, B.e, Ç.a, Çər, C.a, Cüm, Şən | Mimi's own table (alarm-parse.ts, tested). Standard one-letter forms collide (B./B.e, Ç./Ç.a, C./C.a, Ş.), and seven round chips must all differ. |
| Good morning / afternoon / evening | Sabahınız xeyir / Gününüz xeyir / Axşamınız xeyir | |
| Mimi's voice | First person, playful ("Bunu yeyə bilmirəm") | The converter "eats" files. |
| Quit Mimi (tray) | Mimidən çıx | Same stem-imperative style as the other menu items. "Mimi" ends in the front vowel i, so "-dən", joined without a hyphen. |
| What's new notice | Versiya {v}: {line} | Same length as the old "Yenilik {v}:" (the notice has a hard limit of 46 characters). Release lines stay at 29 characters or fewer. |
| Third-party UI names the user must find (Agree, Settings, Desktop app) | «Agree» | Written in « » and left in English. Brands and product names stay plain (Spotify, Google Cloud). |
| Connection / offline | əlaqə | "İnternet yoxdur" for no internet; "əlaqə yoxdur" for a service. |
| Advanced | Qabaqcıl | "Əlavə" is kept for "Add" ("Əlavə et"). |
| Auto (language chip) | Avto | Short on purpose: four language chips share one row. The full word is "Avtomatik". |
| Done (Today) | Bitdi | The key and the section for a finished task. A task is "Tapşırıq". |
| Task (Today) | Tapşırıq | A to-do item. "Vaxtı çatıb" for a task that is due. No suffix after a placeholder. |
