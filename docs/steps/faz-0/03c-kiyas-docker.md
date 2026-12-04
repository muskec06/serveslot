# 03c — Kıyas: Docker/Podman

**Amaç:** İki aşamalı zincirde açılış (ilk kayda süre) ve toplam bellek: hostslotd vs Docker
(Edgeslot'un scripts/docker_compare.py yöntemiyle).

**Oku:** 03b'nin devir notu; Edgeslot scripts/docker_compare.py.

**Yapılacaklar**
- Docker makinede var (dockerd elle başlatılabiliyor, cgroup v1). İmaj scratch'tan, statik ikiliyle (ağ gerekmez).
- Ölçüm: ilk kayda süre, toplam RSS (daemon'lar dahil ve hariç), büyük kayıt aktarımı mümkünse.
- results/<tarih>-x86-docker-kiyas.json. Podman yoksa "ölçülmedi".

**Bitti sayılır:** Ölçüm ya da "ölçülmedi + neden"; sonuç repoda; tek komut.

**Kapsam dışı:** gRPC (03a), WASM (03b).
