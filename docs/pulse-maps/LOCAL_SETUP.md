# Pulse Maps — Local Setup

**Status:** Milestone 1 — development configuration only  
**Important:** Heavy map services (Valhalla, Photon, OSM import) are NOT run on this developer machine due to resource constraints. Docker configuration is provided for a server/cloud deployment.

---

## Prerequisites

| Tool | Required for | Notes |
|------|-------------|-------|
| Node.js `>=22.12.0` | Partner web and Windows packaging | Required by patched Electron build dependencies |
| Flutter SDK `>=3.44.0` (Dart `^3.12.2`) | Mobile app | Required |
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

## Flutter mobile app

```powershell
cd pulse/mobile
flutter pub get
flutter analyze
flutter test
```

Run with Supabase configuration. `MAPS_API_URL` is optional and enables address
search against the Pulse service. Release builds also require a licensed or
Pulse-hosted `MAPS_STYLE_URL`; debug builds use the MapLibre demo style only when
no style URL is supplied.

```powershell
flutter run `
  --flavor plsAcme `
  -t lib/main.dart `
  --dart-define=SUPABASE_URL=https://<project>.supabase.co `
  --dart-define=SUPABASE_ANON_KEY=<publishable-key> `
  --dart-define=MAPS_API_URL=https://api.example.com `
  --dart-define=MAPS_STYLE_URL=https://tiles.example.com/style.json
```

For the Android driver app, use `--flavor plsAcmePulser -t lib/main_pulser.dart`.
Build the partner debug APK with
`flutter build apk --debug --flavor plsAcme -t lib/main.dart`.

## Mapping services (Docker Compose)

The `docker-compose.maps.yml` supplied in the workspace parent (not yet in the
Git repository) defines:
- `valhalla` — routing engine (OSM graph build)
- `photon` — geocoding / address search
- `postgis` — spatial database for service zones

These services are heavy (several GB RAM for OSM import). Do not run all on a laptop without confirming available memory.

```powershell
docker compose -f ..\docker-compose.maps.yml up -d
```

## Environment variables

Add to `.env` (never commit real values):

| Variable | Description | Example |
|----------|-------------|---------|
| `MAPS_TILE_URL` | Pulse tile endpoint or licensed provider | `https://tiles.pulse.example.com/{z}/{x}/{y}.pbf` |
| `MAPS_STYLE_URL` | MapLibre style URL passed at mobile build time | `https://tiles.pulse.example.com/style.json` |
| `VITE_MAP_STYLE_URL` | Public style JSON URL for the partner web map | `https://tiles.pulse.example.com/style.json` |
| `MAPS_API_URL` | Base URL for the Pulse service map search endpoint | `https://api.pulse.example.com` |
| `MAPS_ROUTING_URL` | Valhalla/OSRM routing endpoint | `http://valhalla:8002/route` |
| `MAPS_GEOCODING_URL` | Photon geocoding endpoint | `http://photon:2302/api` |
| `MAPS_API_KEY` | Tile provider API key (if applicable) | — |

## What is NOT run locally

- OSM Nigeria PBF import (several GB, hours of processing)
- Valhalla graph construction (high RAM)
- Full vector tile generation for production
- Production tile hosting and geocoding/routing provider configuration
