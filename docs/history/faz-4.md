

### faz-4/02-bagimlilik-lisans-denetimi — tamam (184c1d0)
- Ne var: scripts/license_audit.py (`cargo metadata` kapanışı, SPDX ifade denetimi, OSV querybatch, `--offline`); THIRD_PARTY_NOTICES.md; linux.yml `audit` işi
- Sonraki adımın kullanacağı: paketlere THIRD_PARTY_NOTICES.md + LICENSE girer
- Çalıştır: `python3 scripts/license_audit.py`
- Ölçüm: 28 dış crate, izinsiz lisans 0, bilinen açık 0 (OSV, 2026-12-07; results/2026-12-07-lisans-denetimi.json)
- Karar: D-052
- Açık: ticari lisans metni ve CLA kullanıcıda (D-047)
