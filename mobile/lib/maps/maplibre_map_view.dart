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
import 'package:maplibre_gl/maplibre_gl.dart';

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
  MaplibreMapController? _controller;
  final _markers = <String, Marker>{};
  bool _mapReady = false;
  String? _error;

  @override
  void dispose() {
    _controller?.dispose();
    super.dispose();
  }

  void _onMapCreated(MaplibreMapController controller) {
    _controller = controller;
    _applyMarkers(widget.markers);
    setState(() {
      _mapReady = true;
    });
  }

  void _onStyleLoaded() {
    setState(() {
      _mapReady = true;
    });
  }

  void _onMapError(Object error, StackTrace? stack) {
    setState(() {
      _error = error.toString();
    });
  }

  void _applyMarkers(List<PulseMapMarker> markers) {
    final ctl = _controller;
    if (ctl == null) return;
    _markers.clear();
    for (final m in markers) {
      _markers[m.id] = Marker(
        point: LatLngPoint(m.point.latitude, m.point.longitude),
        width: 32,
        height: 32,
        builder: (ctx) => Container(
          decoration: BoxDecoration(
            color: m.color,
            borderRadius: BorderRadius.circular(8),
            border: Border.all(color: Colors.white, width: 2),
          ),
          child: Center(
            child: Icon(
              m.icon ?? Icons.location_on_rounded,
              color: Colors.white,
              size: 20,
            ),
          ),
        ),
      );
      ctl.addMarker(_markers[m.id]!);
    }
  }

  void _updateMarkers(List<PulseMapMarker> markers) {
    final ctl = _controller;
    if (ctl == null) return;
    final currentIds = markers.map((m) => m.id).toSet();
    _markers.removeWhere((id, _) => !currentIds.contains(id));
    for (final m in markers) {
      if (_markers.containsKey(m.id)) continue;
      _markers[m.id] = Marker(
        point: LatLngPoint(m.point.latitude, m.point.longitude),
        width: 32,
        height: 32,
        builder: (ctx) => Container(
          decoration: BoxDecoration(
            color: m.color,
            borderRadius: BorderRadius.circular(8),
            border: Border.all(color: Colors.white, width: 2),
          ),
          child: Center(
            child: Icon(
              m.icon ?? Icons.location_on_rounded,
              color: Colors.white,
              size: 20,
            ),
          ),
        ),
      );
      ctl.addMarker(_markers[m.id]!);
    }
  }

  @override
  Widget build(BuildContext context) {
    return ClipRRect(
      borderRadius: BorderRadius.circular(16),
      child: Stack(
        children: [
          SizedBox(
            height: widget.height,
            width: double.infinity,
            child: MaplibreMap(
              initialCameraPosition: CameraPosition(
                target: LatLng(
                  widget.initialCenter.latitude,
                  widget.initialCenter.longitude,
                ),
                zoom: widget.initialZoom,
              ),
              styleString: pulseMapStyleUrl(),
              onMapCreated: _onMapCreated,
              onStyleLoaded: _onStyleLoaded,
              onMapTap: (point, _) {
                if (widget.onTap != null && widget.enabled) {
                  widget.onTap!(
                    LatLng(point.latitude, point.longitude),
                  );
                }
              },
              myLocationEnabled: false,
              myLocationTrackingMode: MyLocationTrackingMode.none,
              compassEnabled: false,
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
                    const Icon(
                      Icons.map_outlined,
                      color: pulseMuted,
                      size: 40,
                    ),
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
                        style: TextStyle(
                          color: pulseMuted,
                          fontSize: 11,
                        ),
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
                padding: const EdgeInsets.symmetric(
                  horizontal: 8,
                  vertical: 4,
                ),
                decoration: BoxDecoration(
                  color: Colors.white.withValues(alpha: 0.85),
                  borderRadius: BorderRadius.circular(4),
                ),
                child: Text(
                  kOsmAttribution,
                  style: const TextStyle(
                    fontSize: 9,
                    color: pulseMuted,
                  ),
                ),
              ),
            ),
        ],
      ),
    );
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
            const Icon(
              Icons.map_outlined,
              color: pulseMuted,
              size: 40,
            ),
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