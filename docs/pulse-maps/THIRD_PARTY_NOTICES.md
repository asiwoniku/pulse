# Pulse Maps — Third-Party Notices

**Generated:** 2026-11-02  
**Status:** Milestone 1 — development dependencies listed; production licenses to be audited before release

---

## Components

| Component | Version | License | Source | Use in Pulse |
|-----------|---------|---------|--------|--------------|
| MapLibre GL JS | ^6.4.1 (resolved 6.20.0) | BSD-3-Clause | https://github.com/maplibre/maplibre-gl-js | Partner web map rendering |
| MapLibre Flutter (`maplibre_gl`) | ^0.28.1 | BSD-3-Clause | https://github.com/maplibre/flutter-maplibre | Flutter customer app map rendering |
| OpenStreetMap data | N/A | ODbL | https://www.openstreetmap.org/copyright | Map tiles/geocoding source data |
| Valhalla | TBD | TBD | https://github.com/valhalla/valhalla | Routing engine (evaluation) |
| OSRM | TBD | TBD | https://github.com/Project-OSRM/osrm-backend | Routing engine (alternative) |
| Photon | TBD | TBD | https://github.com/komoot/photon | Geocoding / address search |
| Leaflet | ^1.9.4 | BSD-2-Clause | https://github.com/Leaflet/Leaflet | Existing partner-web map (preserved) |

---

## Data licenses

| Data source | License | Attribution required | Notes |
|-------------|---------|---------------------|-------|
| OpenStreetMap (Nigeria extract) | ODbL | Yes — "© OpenStreetMap contributors" | Derivative databases may have share-alike obligations |
| Geofabrik extracts | ODbL (derived from OSM) | Yes | Download from https://download.geofabrik.de/africa/nigeria.html |

---

## Attribution requirements

- OpenStreetMap attribution must be displayed on all map surfaces (Flutter `PulseMap` and React `PulseMap` both include it)
- Do not hide attribution behind controls
- MapLibre demo style (`demotiles.maplibre.org`) is development-only; production must use a licensed or self-hosted tile source with proper attribution
- Do not use the public OSM standard tile server as an unlimited commercial tile backend

---

## License audit (pending)

Before production, verify:
1. Exact license of `maplibre_gl` Flutter package (confirm BSD-3-Clause)
2. Exact license of `maplibre-gl` npm package (confirm BSD-3-Clause)
3. Valhalla license and whether it permits self-hosted commercial use
4. OSRM license compatibility
5. Photon license and dependency licenses
6. Tile style/font/sprite licenses for any production tile source
7. Whether ODbL share-alike applies to derived vector tiles or routing graphs
