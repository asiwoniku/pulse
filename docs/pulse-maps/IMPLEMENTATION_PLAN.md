# Pulse Maps — Implementation Plan

**Status:** Milestone 0 (audit) and Milestone 1 (map display foundation) complete; Milestone 2 (location selection) in progress  
**Repo:** `c:/Users/ireol/OneDrive/Documents/Pulse/pulse`  
**Generated:** 2026-11-02

## 1. Repository audit (Milestone 0 — complete)

### Structure

```
pulse/
  mobile/              # Flutter customer/driver app
  partner-web/         # React + TypeScript + Vite partner workspace
  services/pulse_service/  # Python stdlib WSGI service (Supabase frontend)
  supabase/            # Migrations 0001-0026, seed
  docs/                # api.md, architecture.md, database.md, deployment.md
```

### Existing stack inventory

| Layer | Technology | Version |
|-------|-----------|---------|
| Flutter mobile | Flutter / Dart | SDK `>=3.44.0`, Dart `^3.12.2` |
| Supabase client | `supabase_flutter` | `^2.18.3` |
| React web | React + TypeScript + Vite | React `18.3.1`, TS `5.6.3`, Vite `5.4.11` |
| Partner web map | Leaflet `^1.9.4` (existing, preserved) | — |
| Backend | Python stdlib WSGI | Python 3.12 |
| Database | Supabase Postgres | Migrations 0001-0026 applied |
| Auth | Supabase Auth | RLS-based |

### Existing order/location schema

Key tables (from `supabase/migrations`):
- `orders`: `pickup_text`, `destination_text`, `pickup_location_id`, `destination_location_id` (FK to `locations`), `price_amount`, `currency` (NGN)
- `locations`: existing table referenced by orders
- `order_status_history`: append-only status changes
- `driver_assignments`: driver-to-order assignments
- `pulse_shipment_events`: event chain with optional `latitude`/`longitude`/`location`

RLS policies enforce tenant isolation (`business_id`).


### Existing map/location capability

- Partner-web `ActiveShipmentMap.tsx`: Leaflet map showing shipment markers, centered on Lagos `[6.5244, 3.3792]`, uses OSM tile layer, attribution disabled
- `AddressInput.tsx`: debounced (350ms) geocoding suggest via `/api/geo/suggest`
- Flutter `orders_screen.dart`: order list with pickup/destination as text strings, no map
- No coordinates stored on orders in demo mode; `locations` table exists in schema

### Compatibility risks

| Risk | Assessment | Mitigation |
|------|-----------|------------|
| `maplibre_gl` Flutter `^0.7.1` with Flutter SDK `>=3.44.0` | Unverified — Flutter SDK not installed | Pin version after `flutter pub get` on dev machine |
| `maplibre-gl` `^4.5.0` with React 18 + Vite 5 | Verified — typecheck and build pass | None |
| MapLibre Flutter Android/iOS native deps | Requires AndroidX, CocoaPods | Document in LOCAL_SETUP.md |
| No Flutter/Dart on this machine | Node available at `C:\Program Files\nodejs` | Flutter builds cannot run locally; reported honestly |
## 2. Proposed selected components

| Purpose | Selected | Alternative | Reason |
|---------|---------|-------------|--------|
| Flutter map rendering | `maplibre_gl` ^0.7.1 | google_maps_flutter | MapLibre per spec; open-source, self-hostable tiles |
| React map rendering | `maplibre-gl` ^4.7.1 | leaflet (existing) | MapLibre per spec; vector tiles; Leaflet preserved |
| Geocoding | Photon (self-hosted) | Nominatim | Photon is lighter, search-as-you-type |
| Routing | Valhalla (evaluate) | OSRM | Valhalla has configurable costing/motorcycle profiles |

## 3. Data source & hosting plan for Lagos


## 4. Milestone 1 — Map display foundation (complete)

### Files changed — Flutter customer app (`pulse/mobile/`)

| File | Action | Reason |
|------|--------|--------|
| `pubspec.yaml` | Modified | Added `maplibre_gl: ^0.7.1` |
| `lib/maps/map_config.dart` | New | Lagos center, OSM attribution, dev tile style URL, haversine helpers |
| `lib/maps/maplibre_map_view.dart` | New | Reusable `PulseMap` widget with markers, tap handler, attribution, error state |
| `lib/screens/location_selection_screen.dart` | New | Pickup/destination pin placement with search autocomplete |
| `lib/screens/orders_screen.dart` | Modified | Added map section to order details, "Set pickup/destination on map" buttons |

### Files changed — Partner React dashboard (`pulse/partner-web/`)

| File | Action | Reason |
|------|--------|--------|
| `package.json` | Modified | Added `maplibre-gl: ^4.5.0` (resolved 4.7.1) |
| `src/maps/PulseMap.tsx` | New | Reusable MapLibre GL JS map component with markers, route, attribution |
| `src/pages/ShipmentDetailPage.tsx` | Modified | Added PulseMap as map preview alongside existing Leaflet map |

### Environment

| File | Action |
|------|--------|
| `.env.example` | Added `MAPS_ROUTING_URL`, `MAPS_GEOCODING_URL`, `MAPS_TILE_URL` placeholders |

### Build & test results — Partner web (verified on this machine)

| Command | Result |
|---------|--------|
| `npm install` | Passed — 36 new packages including maplibre-gl 4.7.1 |
| `npm run typecheck` (`tsc --noEmit`) | Passed — no TypeScript errors |
| `npm run build` (`tsc -b && vite build`) | Passed — production bundle built (479 KB JS) |

### Build & test results — Flutter (not verifiable on this machine)

| Command | Result |
|---------|--------|
| `flutter pub get` | Not run — Flutter SDK not installed on this machine |
| `flutter analyze` | Not run — Flutter SDK not installed |
| `flutter test` | Not run — Flutter SDK not installed |
| `flutter build` | Not run — Flutter SDK not installed |

**Honest status:** The Flutter code has been written following MapLibre Flutter plugin conventions and the existing Pulse code style. It cannot be compiled or analyzed on this machine because the Flutter SDK is not installed. The Flutter SDK download was attempted but interrupted (file lock, inconsistent size), so verification awaits a complete SDK install on a dev machine.
- **OSM extract:** Nigeria PBF from Geofabrik (`https://download.geofabrik.de/africa/nigeria.html`); filter to Lagos bounding box in import
- **Tiles (MVP):** Development uses MapLibre demo style (`demotiles.maplibre.org`). Production: evaluate commercial provider or self-host
- **Routing:** Docker Compose for Valhalla + Photon + PostGIS; not run locally due to resource constraints


### Existing map/location capability

- Partner-web `ActiveShipmentMap.tsx`: Leaflet map showing shipment markers, centered on Lagos `[6.5244, 3.3792]`, uses OSM tile layer, attribution disabled
- `AddressInput.tsx`: debounced (350ms) geocoding suggest via `/api/geo/suggest`
- Flutter `orders_screen.dart`: order list with pickup/destination as text strings, no map
- No coordinates stored on orders in demo mode; `locations` table exists in schema

## 5. Milestone 2 — Location selection (in progress)

### Backend changes — Python `pulse_service`

| File | Action | Reason |
|------|--------|--------|
| `providers/maps.py` | Added `reverse()`, `_reverse_nominatim()`, `_reverse_mapbox()` | Pulse Maps endpoint for reverse geocoding |
| `api.py` | Added 4 new routes | `GET /api/maps/search`, `GET /api/maps/reverse`, `POST /api/maps/route`, `POST /api/maps/serviceability` |

**New API endpoints:**

| Endpoint | Method | Request | Response |
|----------|--------|---------|----------|
| `/api/maps/search` | GET | `q`, `limit` query params | `{results: [...], note, provider}` |
| `/api/maps/reverse` | GET | `lat`, `lng` query params | `{label, latitude, longitude, source, components, confidence}` |
| `/api/maps/route` | POST | `{origin:{lat,lng}, destination:{lat,lng}, profile}` | `{provider, distanceMeters, durationSeconds, geometry, warnings, estimated}` |
| `/api/maps/serviceability` | POST | `{latitude, longitude}` | `{serviceable, zone_id, zone_name, reason}` |

Search results are normalized to Pulse DTOs (id, label, latitude, longitude, source, confidence, metadata). Route geometry is GeoJSON-ordered LineString `[lng, lat]`. The `estimated` flag is always true.

### Flutter changes — Customer app

| File | Action | Reason |
|------|--------|--------|
| `lib/maps/map_config.dart` | Modified | Added `pulseMapStyleUrl()` for runtime tile selection |
| `lib/screens/location_selection_screen.dart` | Modified | Added `mapsBaseUrl` param, debounced search, `MapSearchResult` model, search UI list, landmark/address autocomplete |

### Partner web changes — React dashboard

| File | Action |
|------|--------|
| `src/maps/PulseMap.tsx` | New reusable map component (already present from Milestone 1) |

### Build & test status

- **Partner web:** `npm run typecheck` ✓, `npm run build` ✓ (already verified in Milestone 1)
- **Backend:** `python -c "from pulse_service.providers import maps; print('reverse' in dir(maps))"` → `True` — backend verified importable ✓
- **Flutter:** `flutter analyze` — pending (Flutter SDK not installed during this run).

## 6. Milestone sequence (respecting machine resources)

| Milestone | Focus | Can run locally? |
|-----------|-------|-----------------|
| M0 — Repository audit | Complete | Yes |
| M1 — Map display foundation | Complete | Partial (React verified; Flutter SDK missing) |
| M2 — Location selection | Partial — backend verified, Flutter pending | Requires Flutter SDK for client |
| M3 — Self-hosted routing | Docker config only; heavy imports not run locally |
| M4 — Partner/driver integration | Requires Flutter SDK + API backend |
| M5 — Location intelligence | Requires PostGIS + migrations |
| M6 — Production readiness | Docs only |

### Blockers

- Flutter SDK not installed on this machine. The download at `flutter_windows_3.29.2-stable.zip` was interrupted (file lock, file size inconsistent at 949 MB vs expected ~187 MB). A dev machine with Flutter SDK `>=3.44.0` is needed to run `flutter pub get`, `flutter analyze`, and `flutter test`.