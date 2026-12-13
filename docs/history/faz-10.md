# Faz 10 — v0.1.0 yayın hazırlığı (geçmiş)

## Faz 10 tablosu

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-changelog-ve-belge-tutarliligi](../steps/faz-10/01-changelog-ve-belge-tutarliligi.md) | tamam | (5820057) |
| [02-belgeden-kurulum-dumani](../steps/faz-10/02-belgeden-kurulum-dumani.md) | tamam | (bcaeddad, 098c48a) |
| [03-imzali-yayin-provasi](../steps/faz-10/03-imzali-yayin-provasi.md) | tamam | (8acf06b, b11a083) |
| [04-faz10-kapisi](../steps/faz-10/04-faz10-kapisi.md) | tamam | (277255d, 9391618) |


## Eski devir notları

### faz-10/01-changelog-ve-belge-tutarliligi — tamam (5820057)
- Ne var: CHANGELOG [0.1.0] Faz 5–9 (ödünç API, kayıpsız konular, root'suz kullanıcı oturumu, gözlemlenebilirlik, Security, Versions); VERSIONING protokol 5 (3–5 sunulur), düzen 2; scripts/docs_check.py (results, scripts, examples vb. yolları, `{a,b}` ve `*` desenleri, göreli bağlantılar) check.sh `docs-check` aşamasında; "SDK today" etiketleri düzeltildi
- Sonraki adımın kullanacağı: `python3 scripts/docs_check.py`; README "Quick start" ve docs/INSTALL.md komut blokları (02 duman testi)
- Çalıştır: `python3 scripts/docs_check.py`
- Ölçüm: yok (14 belge, 0 kırık başvuru; sahte başvurular 4/4 yakalandı)
- Karar: yok
- Açık/sorun: VERSIONING protokol 4 diyordu (kod 5) — düzeltildi; belge denetimi kod bloklarındaki yolları da sayar (okurun oluşturacağı yollar `<...>` ile yazılmalı)
