

### bağımsızlık (D-023) — tamam (9e74af1)
- Ne var: crates/serveslot-core, serveslot-proto, serveslot-sdk (sabit rev 06b72dc'den alınıp yeniden adlandırıldı); sdk/c/serveslot_plugin.h (`ssp_`), sdk/python/serveslot_plugin.py; docs/PROTOCOL.md, MANIFEST.md, PACKAGE.md; Edgeslot git bağımlılığı ve scripts/sdk_path.sh yok
- Sonraki adımın kullanacağı: çekirdek değişikliği doğrudan crates/serveslot-core'da (supervisor.rs log iş parçacığı → 04; selfupdate.rs → 06b)
- Çalıştır: `bash scripts/check.sh` (99 test yeşil); `python3 scripts/doc_check.py` 3/3
- Karar: D-023 (D-003/015/016/021'in yerine). Ortam değişkenleri SERVESLOT_*, paket imza etiketi `serveslot .slot v1`; bench yol adları `ring`, `ring-copy`, `ring-lossless`.
- Açık: edgeslotd CLI'sini çalıştıran çekirdek testleri (check_cli, install, live_update, package, rollback, runtime_update, supervisor) alınmadı; serveslotd testleri paket/geri almayı kapsıyor, supervisor testi 04/06b'de serveslotd'ye taşınmalı.

## Faz 1

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-yeni-ad](steps/faz-1/01-yeni-ad.md) | tamam | 283d92d |
| [02-edgeslot-buyuk-kayit](steps/faz-1/02-edgeslot-buyuk-kayit.md) | tamam | 8a525e5 (Edgeslot 264a990, dal) |
| [03-edgeslot-kopyasiz-okuma](steps/faz-1/03-edgeslot-kopyasiz-okuma.md) | tamam | 83ab61b (Edgeslot 06b72dc, dal) |
| [04-gunluk-kancasi](steps/faz-1/04-gunluk-kancasi.md) | tamam | 67de85b |
| [05-sdk-c-python](steps/faz-1/05-sdk-c-python.md) | tamam | e327e30 |
| [06a-paket-geri-alma](steps/faz-1/06a-paket-geri-alma.md) | tamam | da24144 |
| [06b-kendini-guncelleme](steps/faz-1/06b-kendini-guncelleme.md) | tamam | c71431a |
| [07a-medya-hatti-olcum](steps/faz-1/07a-medya-hatti-olcum.md) | tamam | d3f1e38 |
| [07c-dagitim-olcum](steps/faz-1/07c-dagitim-olcum.md) | tamam | 642d5ae |
| [07b-medya-hatti-serveslotd](steps/faz-1/07b-medya-hatti-serveslotd.md) | tamam | 3d853d6 |
| [08-cgroup-v2-olcum](steps/faz-1/08-cgroup-v2-olcum.md) | tamam | 7742db2 |
| [09-belgeler](steps/faz-1/09-belgeler.md) | tamam | 7061632 |
| [10a-faz1-ara-kapi](steps/faz-1/10a-faz1-ara-kapi.md) | tamam | 802e5da |
| [10b-faz1-kapisi](steps/faz-1/10b-faz1-kapisi.md) | tamam | (faz sonu commit) |

Durum değerleri: bekliyor · yarım · tamam · atlandı · ertelendi

