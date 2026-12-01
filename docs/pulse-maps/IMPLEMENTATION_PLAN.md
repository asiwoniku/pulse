# Pulse Maps — Implementation Plan

**Status:** M0 complete; M1 build and test foundation verified; M2 location selection is partial. Production still requires backend, Supabase, and licensed map-style configuration.
**Repo:** `c:/Users/ireol/OneDrive/Documents/Pulse/pulse`  
**Updated:** 2026-12-01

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
| Flutter mobile | Flutter / Dart | Flutter 3.44.8, Dart 3.12.2 |
| Supabase client | `supabase_flutter` | `^2.18.3` |
| React web | React + TypeScript + Vite | React `18.3.1`, TS `5.6.3`, Vite `6.4.6` |
| Partner web map | MapLibre GL JS `^6.4.1`, Leaflet `^1.9.4` (existing) | — |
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
- Flutter orders screen: map preview is available only in the explicit offline/demo view; live booking and shipment creation do not yet persist map-selected coordinates
- No coordinates stored on orders in demo mode; `locations` table exists in schema

### Compatibility risks

| Risk | Assessment | Mitigation |
|------|-----------|------------|
| Flutter `maplibre_gl ^0.28.1` | `flutter analyze`, all tests, and the Acme Android debug APK build pass | Release builds still need production map-style configuration |
| MapLibre GL JS `^6.4.1` and Vite `^6.4.4` | Typecheck, web build, and Windows installer pass; critical/high audit findings cleared | 6 moderate npm audit findings remain in Electron Builder's toolchain |
| Android build output in OneDrive worktree | Gradle cleanup is blocked by OneDrive reparse-point files | Build from a local temp/worktree outside OneDrive |
| Live backend and mapping | Not configured or deployed in this environment | Supply Supabase/API configuration and a licensed or Pulse-hosted style/tile source |
## 2. Proposed selected components

| Purpose | Selected | Alternative | Reason |
|---------|---------|-------------|--------|
| Flutter map rendering | `maplibre_gl` ^0.28.1 | google_maps_flutter | MapLibre per spec; open-source, self-hostable tiles |
| React map rendering | `maplibre-gl` ^6.4.1 | leaflet (existing) | MapLibre per spec; vector tiles; Leaflet preserved |
| Geocoding | Photon (self-hosted) | Nominatim | Photon is lighter, search-as-you-type |
| Routing | Valhalla (evaluate) | OSRM | Valhalla has configurable costing/motorcycle profiles |

## 3. Data source & hosting plan for Lagos


## 4. Milestone 1 — Map display foundation (complete)

### Files changed — Flutter customer app (`pulse/mobile/`)

| File | Action | Reason |
|------|--------|--------|
| `pubspec.yaml` | Modified | Added `maplibre_gl: ^0.28.1` and direct HTTP dependency |
| `lib/maps/map_config.dart` | New | Lagos center, OSM attribution, dev tile style URL, haversine helpers |
| `lib/maps/maplibre_map_view.dart` | New | Reusable `PulseMap` widget with markers, tap handler, attribution, error state |
| `lib/screens/location_selection_screen.dart` | New | Pickup/destination pin placement with search autocomplete |
| `lib/screens/orders_screen.dart` | Modified | Added map section to order details, "Set pickup/destination on map" buttons |

### Files changed — Partner React dashboard (`pulse/partner-web/`)

| File | Action | Reason |
|------|--------|--------|
| `package.json` | Modified | Declared Electron/map dependencies; upgraded MapLibre and Vite to patched versions |
| `src/maps/PulseMap.tsx` | New | Reusable MapLibre GL JS map component with markers, route, attribution |
| `src/pages/ShipmentDetailPage.tsx` | Modified | Added PulseMap as map preview alongside existing Leaflet map |

### Environment

| File | Action |
|------|--------|
| `.env.example` | Added `MAPS_ROUTING_URL`, `MAPS_GEOCODING_URL`, `MAPS_TILE_URL` placeholders |

### Build & test results — Partner web (verified on this machine)

| Command | Result |
|---------|--------|
| `npm install` | Passed — dependency lockfile updated and clean-install dry run verified |
| `npm run typecheck` (`tsc --noEmit`) | Passed — no TypeScript errors |
| `npm run build` (`tsc -b && vite build`) | Passed — production bundle built (479 KB JS) |

### Build & test results — Flutter

| Command | Result |
|---------|--------|
| `flutter pub get` | Passed |
| `flutter analyze` | Passed — no issues |
| `flutter test` | Passed — all 12 tests |
| `flutter build apk --debug --flavor plsAcme -t lib/main.dart` | Passed from a temp copy outside OneDrive |

Android product flavors must be explicit when building. An unflavored build may generate flavor APKs but fail Flutter's default APK discovery.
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

- **Partner web:** `npm run typecheck` ✓, `npm run build` ✓, Windows Electron installer ✓
- **Backend:** `python -c "from pulse_service.providers import maps; print('reverse' in dir(maps))"` → `True` — backend verified importable ✓
- **Flutter:** `flutter analyze` ✓, all 12 tests ✓, Acme debug APK ✓
- **Production map style:** partner web requires `VITE_MAP_STYLE_URL`; mobile release requires `MAPS_STYLE_URL`. Debug-only demo map styles are not production tile hosting.

## 6. Milestone sequence (respecting machine resources)

| Milestone | Focus | Can run locally? |
|-----------|-------|-----------------|
| M0 — Repository audit | Complete | Yes |
| M1 — Map display foundation | Verified on web and Android debug builds | Yes |
| M2 — Location selection | Search UI/API path exists; not integrated with live booking persistence | Yes, with configured service |
| M3 — Self-hosted routing | Docker config only; mapping services not deployed | Requires Docker/server resources |
| M4 — Partner/driver integration | Driver actions exist in mobile; not fully integrated into live customer/partner flows | Requires API/backend configuration |
| M5 — Location intelligence | Serviceability and spatial data need production PostGIS setup | Requires database migrations/data |
| M6 — Production readiness | Provider configuration, deployment, signing, and operational checks remain | Requires production infrastructure |

### Blockers

- No live Supabase credentials, production API deployment, or map style/tile provider configuration were supplied; live data and production maps cannot be verified without them.
- The Docker mapping services are not deployed here. Production geocoding, routing, service zones, notifications, and provider webhooks still need infrastructure and integration work.