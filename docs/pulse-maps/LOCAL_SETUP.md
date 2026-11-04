# Pulse Maps — Local Setup

**Status:** Milestone 1 — development configuration only  
**Important:** Heavy map services (Valhalla, Photon, OSM import) are NOT run on this developer machine due to resource constraints. Docker configuration is provided for a server/cloud deployment.

---

## Prerequisites

| Tool | Required for | Notes |
|------|-------------|-------|
| Node.js (18+) | Partner web | Available at `C:\Program Files\nodejs` |
| Flutter SDK `>=3.44.0` | Customer Flutter app | NOT installed on this machine |
| Docker + Compose | Mapping services (Valhalla, Photon, tiles) | Optional for local dev |
| Python 3.12 | Backend service | Already used by `pulse_service` |

---

## Partner web (React + MapLibre)

```powershell
cd pulse/partner-web
npm install
npm run dev        # http://127.0.0.1:5173
```

The dev server proxies `/api` to `http://127.0.0.1:8000` (the Python service). The Python service must be running first:

```powershell
cd pulse/services
python run.py      # http://127.0.0.1:8000
```

## Flutter customer app

Flutter SDK is not installed on this machine. On a dev machine with Flutter:

```powershell
cd pulse/mobile
flutter pub get    # fetches maplibre_gl and other deps
flutter analyze    # static analysis
flutter test       # run unit/widget tests
```

Run with Supabase configuration:

```powershell
flutter run \
  --dart-define=SUPABASE_URL=https://<project>.supabase.co \
  --dart-define=SUPABASE_ANON_KEY=<publishable-key>
```

## Mapping services (Docker Compose)

The `docker-compose.maps.yml` at the repo root defines:
- `valhalla` — routing engine (OSM graph build)
- `photon` — geocoding / address search
- `postgis` — spatial database for service zones

These services are heavy (several GB RAM for OSM import). Do not run all on a laptop without confirming available memory.

```powershell
docker compose -f docker-compose.maps.yml up -d
```

## Environment variables

Add to `.env` (never commit real values):

| Variable | Description | Example |
|----------|-------------|---------|
| `MAPS_TILE_URL` | Pulse tile endpoint or licensed provider | `https://tiles.pulse.example.com/{z}/{x}/{y}.pbf` |
| `MAPS_ROUTING_URL` | Valhalla/OSRM routing endpoint | `http://valhalla:8002/route` |
| `MAPS_GEOCODING_URL` | Photon geocoding endpoint | `http://photon:2302/api` |
| `MAPS_API_KEY` | Tile provider API key (if applicable) | — |

## What is NOT run locally

- OSM Nigeria PBF import (several GB, hours of processing)
- Valhalla graph construction (high RAM)
- Full vector tile generation for production
- Flutter builds (no Flutter SDK on this machine)
