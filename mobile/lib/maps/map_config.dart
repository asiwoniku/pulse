/// Pulse Maps configuration for the Flutter customer app.
///
/// MapLibre is a renderer; it does not supply map data by itself. Tiles/styles
/// are configured here. Development uses a documented, permitted demo style.
/// Production should point to a Pulse tile endpoint or a properly licensed
/// provider. Never bake a demo tile URL into production builds.
library;

import 'dart:math' as math;

import 'package:flutter/foundation.dart';

import '../config.dart';

/// Initial camera position: Lagos, Nigeria.
const kLagosCenter = LatLng(6.5244, 3.3792);
const kLagosZoom = 11.0;

/// Map attribution required for OpenStreetMap data.
const kOsmAttribution = '© OpenStreetMap contributors';

/// Development map style (MapLibre demo style using OSM data).
///
/// This is explicitly development-only. Per the Pulse Maps specification,
/// production must use a self-hosted tile service or a properly licensed
/// tile provider, configured via environment variables.
const kDevelopmentStyleUrl = 'https://demotiles.maplibre.org/style.json';

/// Development tile source label, shown in debug attribution.
const kDevelopmentTileLabel = 'Development — MapLibre demo style (OSM)';

class LatLng {
  final double latitude;
  final double longitude;

  const LatLng(this.latitude, this.longitude);

  double distanceTo(LatLng other) {
    const earthRadiusKm = 6371.0;
    final dLat = _degreesToRadians(other.latitude - latitude);
    final dLon = _degreesToRadians(other.longitude - longitude);
    final latitudeRadians = _degreesToRadians(latitude);
    final otherLatitudeRadians = _degreesToRadians(other.latitude);
    final a =
        math.sin(dLat / 2) * math.sin(dLat / 2) +
        math.cos(latitudeRadians) *
            math.cos(otherLatitudeRadians) *
            math.sin(dLon / 2) *
            math.sin(dLon / 2);
    return earthRadiusKm * 2 * math.asin(math.sqrt(a.clamp(0.0, 1.0)));
  }

  @override
  String toString() => '$latitude, $longitude';
}

double _degreesToRadians(double degrees) => degrees * math.pi / 180;

/// Returns null in release builds until a production style URL is configured.
String? pulseMapStyleUrl() {
  if (kDebugMode) {
    return PulseConfig.mapsStyleUrl.isEmpty
        ? kDevelopmentStyleUrl
        : PulseConfig.mapsStyleUrl;
  }
  final styleUrl = PulseConfig.mapsStyleUrl.trim();
  return styleUrl.isEmpty ? null : styleUrl;
}
