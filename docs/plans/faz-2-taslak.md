# Faz 2 (macOS) taslağı

Faz 1 kapısı (10b) geçmeden başlanmaz. Adım dosyaları 10b'de bu taslaktan yazılır.

## Önkoşul (kullanıcı kararı)
- macOS deneme makinesi: kullanıcının Mac'i (Remote Control ile bu oturumlara bağlanır) ya da ücretli CI
  (GitHub Actions macOS dakikası özel repoda ücretli). Ürün/maliyet kararı → sorulacak.
- Çekirdek bu repoda (D-023); platform arayüzü burada yazılır (adım 02). Adım dosyaları: docs/steps/faz-2/ (10b'de yazıldı).

## Taslak adımlar
| No | Adım | Not |
| --- | --- | --- |
| 01 | macos-ortam | deneme makinesi, araç zinciri, `cargo test` çalışıyor mu (derleme açık hata vermeli) |
| 02 | platform-arayuzu (02a proto+sdk, 02b çekirdek) | çekirdekte Linux'a özgü kod arayüz arkasına (memfd, futex, Landlock, seccomp, cgroup) |
| 03 | macos-bellek-ve-sinyal | shm_open/mmap + SCM_RIGHTS fd geçişi; futex yerine `os_sync_wait_on_address` (macOS 14.4+) ya da `__ulock` |
| 04 | macos-sandbox | Seatbelt (`sandbox_init`) profili manifestten; yetki = fd ilkesi korunur |
| 05 | macos-sinirlar | cgroup yok: RLIMIT + `task_policy`; çökme izolasyonu testi |
| 06 | macos-servis | launchd plist, unified logging; `serveslotd run` launchd altında |
| 07 | macos-kiyas | Faz 0/1 kıyasları (halka vs Unix soket vs gRPC, medya hattı) Apple Silicon'da |
| 08 | faz2-kapisi | aynı kapı denetimleri macOS'ta |

## Riskler
- Seatbelt resmî olarak belgelenmemiş/eskimiş; alternatifi yok (App Sandbox CLI süreçlere uygun değil).
- futex eşdeğeri sürüme bağlı; eski macOS için yedek (kqueue/boru) gerekebilir.
