# 01 — Yeni ad

**Amaç:** D-009'daki ad çakışmasını yayın öncesi kapatmak.

**Oku:** docs/DECISIONS.md (D-002, D-009).

**Yapılacaklar**
- Adaylar (Plugslot, Serveslot) crates.io/PyPI/npm/GitHub/alan adı için yeniden denetlenir; "slot" adlarının
  kumar siteleriyle çakışması not edilir. Uygunsa Plugslot, değilse Serveslot (karar DECISIONS'a).
- Crate, ikili, yol (`/var/lib/<ad>`), ortam değişkeni, belge ve unit adları değişir; GitHub repo adı
  API ile değiştirilir (eski ad yönlendirir). Edgeslot adları değişmez.

**Bitti sayılır:** check yeşil; README/SERVER.md/unit yeni adla; repo yeni adla erişilebilir.

**Kapsam dışı:** Marka tescili, alan adı satın alma (kullanıcı kararı).
