# Edgeslot çekirdeğine istekler (Serveslot'tan)

> D-023 (2026-12-05): Serveslot artık Edgeslot'a bağlı değil; aşağıdaki işler bu repoda serveslot-core üzerinde yapılır. Bu dosya tarihçe olarak kalır.

D-003: çekirdek değişikliği önce Edgeslot'ta yapılır, sonra Serveslot rev'i yükseltilir. 2026-12-04'te
Edgeslot'ta başka bir oturum etkin (Faz 4, filo ajanı); çakışmamak için istekler burada sıraya girer (D-015).
Uygulanınca satır "yapıldı (<edgeslot commit>)" olur.

| No | İstek | Neden (ölçüm) | Serveslot adımı |
| --- | --- | --- | --- |
| E-1 | `MAX_RECORD_SIZE` 64 KB → 64 MiB; manifestte yayıncı tarafında isteğe bağlı `capacity` (2'nin kuvveti), halka boyu üst sınırı | 1–4 MB kayıtta halka std IPC'den 1.8–7 kat hızlı ama manifestle kullanılamıyor (results/2026-12-04-x86-gate-faz0.json) | faz-1/02 — yapıldı: Edgeslot dalı serveslot/e1-e2a (264a990), main'e birleşmedi |
| E-2 | SDK'da yuvayı yerinde okuma (ödünç + seqlock doğrulaması) ve isteğe bağlı kayıpsız kip (kredi/geri basınç) | shm-inplace 4 MB'ta Edgeslot halkasının ~2 katı (results/2026-12-04-x86-ipc-kiyas.json); halka kayıplı | faz-1/03 — yapıldı: aynı dal (5b5d614 + 06b72dc), protokol 4; main'e birleşmedi |
| E-3 | Config'te isteğe bağlı eklenti satır alıcısı (ad + satır); dosya günlüğü varsayılan | journald aktarımı şimdi dosya izleyerek (D-011) | faz-1/04 |
| E-5 | `selfupdate`: çalışma zamanı adı ve `--version` öneki parametre (şimdi `edgeslotd` sabit) | serveslotd kendini paketle güncelleyemiyor | faz-1/06b |
| E-4 | `main.rs`'teki run döngüsü kitaplığa (`run_loop`) | serveslotd döngüyü kopyalıyor | — |

Küçük kart varsayılanları değişmemeli (bellek hedefi ≤5 MB, varsayılan halka 256 KB).
