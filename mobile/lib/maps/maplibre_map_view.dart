/// Reusable Pulse map view built on MapLibre Flutter.
///
/// This widget renders a MapLibre map with OpenStreetMap attribution, an
/// initial Lagos camera position, and optional pickup/destination markers. It
/// is designed to be embedded in the existing Pulse order flow rather than as a
/// standalone page.
///
/// Tiles/styles come from `pulseMapStyleUrl()` in `map_config.dart`.
/// Development uses a MapLibre demo style; production must use a Pulse-owned or
/// properly licensed tile source.
library;

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:maplibre_gl/maplibre_gl.dart' as maplibre;

import '../theme.dart';
import 'map_config.dart';

/// Callback when the user taps the map, returning the tapped [LatLng].
typedef OnMapTap = void Function(LatLng point);

/// A map marker shown on the Pulse map.
class PulseMapMarker {
  const PulseMapMarker({
    required this.id,
    required this.point,
    this.icon,
    this.label,
    this.color = pulseTeal,
  });

  final String id;
  final LatLng point;
  final IconData? icon;
  final String? label;
  final Color color;
}

/// A reusable MapLibre map widget.
///
/// [markers] are shown as pins. [onTap] fires when the user taps the map,
/// allowing the caller to move a pin or place a new one. [initialCenter] and
/// [initialZoom] default to Lagos, Nigeria.
class PulseMap extends StatefulWidget {
  const PulseMap({
    super.key,
    this.height = 300.0,
    this.initialCenter = kLagosCenter,
    this.initialZoom = kLagosZoom,
    this.markers = const <PulseMapMarker>[],
    this.onTap,
    this.showAttribution = true,
    this.enabled = true,
  });

  final double height;
  final LatLng initialCenter;
  final double initialZoom;
  final List<PulseMapMarker> markers;
  final OnMapTap? onTap;
  final bool showAttribution;
  final bool enabled;

  @override
  State<PulseMap> createState() => _PulseMapState();
}

class _PulseMapState extends State<PulseMap> {
  maplibre.MapLibreMapController? _controller;
  final _circles = <maplibre.Circle>[];
  bool _mapReady = false;
  bool _styleLoaded = false;
  bool _syncingMarkers = false;
  bool _markersNeedSync = false;
  String? _error;

  @override
  void didUpdateWidget(covariant PulseMap oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (_styleLoaded && oldWidget.markers != widget.markers) {
      unawaited(_syncMarkers());
    }
  }

  void _onMapCreated(maplibre.MapLibreMapController controller) {
    _controller = controller;
  }

  Future<void> _onStyleLoaded() async {
    _styleLoaded = true;
    await _syncMarkers();
    if (!mounted) return;
    setState(() => _mapReady = true);
  }

  Future<void> _syncMarkers() async {
    final ctl = _controller;
    if (ctl == null || !_styleLoaded) return;
    if (_syncingMarkers) {
      _markersNeedSync = true;
      return;
    }
    _syncingMarkers = true;
    try {
      do {
        _markersNeedSync = false;
        await ctl.removeCircles(List<maplibre.Circle>.of(_circles));
        _circles.clear();
        final markers = List<PulseMapMarker>.of(widget.markers);
        for (final marker in markers) {
          _circles.add(
            await ctl.addCircle(
              maplibre.CircleOptions(
                geometry: maplibre.LatLng(
                  marker.point.latitude,
                  marker.point.longitude,
                ),
                circleRadius: 9,
                circleColor: _colorHex(marker.color),
                circleStrokeColor: '#FFFFFF',
                circleStrokeWidth: 3,
                circleOpacity: 1,
              ),
            ),
          );
        }
        if (!_sameMarkers(markers, widget.markers)) {
          _markersNeedSync = true;
        }
      } while (_markersNeedSync && mounted);
      if (mounted) setState(() => _error = null);
    } catch (error) {
      if (mounted) setState(() => _error = error.toString());
    } finally {
      _syncingMarkers = false;
    }
  }

  @override
  Widget build(BuildContext context) {
    final styleUrl = pulseMapStyleUrl();
    if (styleUrl == null) {
      return PulseMapPlaceholder(
        height: widget.height,
        message: 'Configure MAPS_STYLE_URL to enable maps in release builds.',
      );
    }
    return ClipRRect(
      borderRadius: BorderRadius.circular(16),
      child: Stack(
        children: [
          SizedBox(
            height: widget.height,
            width: double.infinity,
            child: maplibre.MapLibreMap(
              initialCameraPosition: maplibre.CameraPosition(
                target: maplibre.LatLng(
                  widget.initialCenter.latitude,
                  widget.initialCenter.longitude,
                ),
                zoom: widget.initialZoom,
              ),
              styleString: styleUrl,
              onMapCreated: _onMapCreated,
              onStyleLoadedCallback: _onStyleLoaded,
              onMapClick: (_, point) {
                if (widget.onTap != null && widget.enabled) {
                  widget.onTap!(LatLng(point.latitude, point.longitude));
                }
              },
              myLocationEnabled: false,
              myLocationTrackingMode: maplibre.MyLocationTrackingMode.none,
              compassEnabled: false,
              attributionEnabled: false,
            ),
          ),
          if (_error != null)
            Container(
              height: widget.height,
              width: double.infinity,
              color: pulseCanvas,
              child: Center(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    const Icon(Icons.map_outlined, color: pulseMuted, size: 40),
                    const SizedBox(height: 8),
                    Text(
                      'Map unavailable',
                      style: TextStyle(
                        color: pulseMuted,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                    const SizedBox(height: 4),
                    Padding(
                      padding: const EdgeInsets.symmetric(horizontal: 24),
                      child: Text(
                        _error!,
                        textAlign: TextAlign.center,
                        style: TextStyle(color: pulseMuted, fontSize: 11),
                      ),
                    ),
                  ],
                ),
              ),
            ),
          if (widget.showAttribution && _mapReady)
            Positioned(
              bottom: 4,
              left: 4,
              child: Container(
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
                decoration: BoxDecoration(
                  color: Colors.white.withValues(alpha: 0.85),
                  borderRadius: BorderRadius.circular(4),
                ),
                child: Text(
                  kOsmAttribution,
                  style: const TextStyle(fontSize: 9, color: pulseMuted),
                ),
              ),
            ),
        ],
      ),
    );
  }

  String _colorHex(Color color) =>
      '#${(color.toARGB32() & 0xFFFFFF).toRadixString(16).padLeft(6, '0')}';

  bool _sameMarkers(List<PulseMapMarker> first, List<PulseMapMarker> second) {
    if (first.length != second.length) return false;
    for (var index = 0; index < first.length; index++) {
      final a = first[index];
      final b = second[index];
      if (a.id != b.id ||
          a.point.latitude != b.point.latitude ||
          a.point.longitude != b.point.longitude ||
          a.color != b.color ||
          a.label != b.label) {
        return false;
      }
    }
    return true;
  }
}

/// Placeholder widget shown when MapLibre is not yet configured.
class PulseMapPlaceholder extends StatelessWidget {
  const PulseMapPlaceholder({
    super.key,
    this.height = 300.0,
    this.message = 'Map component not yet configured',
  });

  final double height;
  final String message;

  @override
  Widget build(BuildContext context) {
    return Container(
      height: height,
      width: double.infinity,
      decoration: BoxDecoration(
        color: pulseCanvas,
        borderRadius: BorderRadius.circular(16),
        border: Border.all(color: const Color(0xFFDDE6E9)),
      ),
      child: Center(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            const Icon(Icons.map_outlined, color: pulseMuted, size: 40),
            const SizedBox(height: 8),
            Text(
              message,
              style: TextStyle(
                color: pulseMuted,
                fontSize: 12,
                fontWeight: FontWeight.w600,
              ),
            ),
          ],
        ),
      ),
    );
  }
}
