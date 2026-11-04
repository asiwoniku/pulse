/// Pulse Maps configuration for the Flutter customer app.
///
/// MapLibre is a renderer; it does not supply map data by itself. Tiles/styles
/// are configured here. Development uses a documented, permitted demo style.
/// Production should point to a Pulse tile endpoint or a properly licensed
/// provider. Never bake a demo tile URL into production builds.
library;

import 'package:flutter/foundation.dart';

/// Initial camera position: Lagos, Nigeria.
const kLagosCenter = LatLng(6.5244, 3.3792);
const kLagosZoom = 11;

/// Map attribution required for OpenStreetMap data.
const kOsmAttribution =
    '© OpenStreetMap contributors';

/// Development map style (MapLibre demo style using OSM data).
///
/// This is explicitly development-only. Per the Pulse Maps specification,
/// production must use a self-hosted tile service or a properly licensed
/// tile provider, configured via environment variables.
const kDevelopmentStyleUrl =
    'https://demotiles.maplibre.org/style.json';

/// Development tile source label, shown in debug attribution.
const kDevelopmentTileLabel = 'Development — MapLibre demo style (OSM)';

class LatLng {
  final double latitude;
  final double longitude;

  const LatLng(this.latitude, this.longitude);

  double get distanceTo(LatLng other) {
    const earthRadiusKm = 6371.0;
    final dLat = _degreesToRadians(other.latitude - latitude);
    final dLon = _degreesToRadians(other.longitude - longitude);
    final a = _sin(dLat / 2) * _sin(dLat / 2) +
        _cos(_degreesToRadians(latitude)) *
            _cos(_degreesToRadians(other.latitude)) *
            _sin(dLon / 2) *
            _sin(dLon / 2);
    final c = 2 * _atan2(_sqrt(a), _sqrt(1 - a));
    return earthRadiusKm * c;
  }

  @override
  String toString() => '$latitude, $longitude';
}

double _degreesToRadians(double deg) => deg * 3.141592653589793 / 180;
double _sin(double x) => (x != 0) ? _sinImpl(x) : 0.0;
double _sinImpl(double x) {
  // Simple Taylor-series sine for radians; sufficient for haversine distance.
  var result = x;
  var term = x;
  var x2 = x * x;
  for (var i = 1; i <= 6; i++) {
    term *= -x2 / ((2 * i) * (2 * i + 1));
    result += term;
  }
  return result;
}

double _cos(double x) => _sin(x + 3.141592653589793 / 2);

double _sqrt(double x) {
  if (x < 0) return double.nan;
  var guess = x;
  for (var i = 0; i < 10; i++) {
    guess = (guess + x / guess) / 2;
  }
  return guess;
}

double _atan2(double y, double x) {
  if (x > 0) return _atan(y / x);
  if (x < 0 && y >= 0) return _atan(y / x) + 3.141592653589793;
  if (x < 0 && y < 0) return _atan(y / x) - 3.141592653589793;
  if (x == 0 && y > 0) return 3.141592653589793 / 2;
  if (x == 0 && y < 0) return -3.141592653589793 / 2;
  return 0.0;
}

double _atan(double x) {
  if (x.abs() > 1) {
    return (x > 0 ? 3.141592653589793 / 2 : -3.141592653589793 / 2) -
        _atan(1 / x);
  }
  var result = x;
  var term = x;
  var x2 = x * x;
  for (var i = 1; i <= 10; i++) {
    term *= -x2 / ((2 * i) * (2 * i + 1));
    result += term;
  }
  return result;
}

/// Returns the style URL to use. In production this should come from
/// environment configuration pointing at Pulse-owned or licensed tiles.
String pulseMapStyleUrl() {
  if (kDebugMode) {
    return kDevelopmentStyleUrl;
  }
  // Production: replace with Pulse tile endpoint or licensed provider URL.
  // Do not ship a demo tile URL in production.
  return kDevelopmentStyleUrl;
}