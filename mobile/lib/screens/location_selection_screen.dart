/// Location selection screen integrated into the Pulse order flow.
///
/// Shows pickup and destination pins on a MapLibre map centered on Lagos,
/// Nigeria. The user can search for addresses, tap the map to move a pin, and
/// confirm coordinates back to the caller. Search calls the Pulse Maps API
/// (`/api/maps/search`) and normalizes results through the Pulse geocoding
/// adapter.
library;

import 'dart:async';
import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:http/http.dart' as http;

import '../maps/map_config.dart';
import '../maps/maplibre_map_view.dart';
import '../config.dart';
import '../theme.dart';

/// Result returned when the user confirms a location.
class LocationSelectionResult {
  const LocationSelectionResult({
    required this.latitude,
    required this.longitude,
    this.label,
    this.isPickup = true,
  });

  final double latitude;
  final double longitude;
  final String? label;
  final bool isPickup;
}

/// A search result returned by the Pulse Maps search endpoint.
class MapSearchResult {
  const MapSearchResult({
    required this.id,
    required this.label,
    required this.latitude,
    required this.longitude,
    this.source,
    this.metadata = const {},
  });

  final String id;
  final String label;
  final double latitude;
  final double longitude;
  final String? source;
  final Map<String, dynamic> metadata;
}

/// Screen for placing pickup/destination pins on a map.
///
/// [title] is shown in the app bar. [initialPoint] is the starting coordinate.
/// [isPickup] determines which pin color/label to use. On confirm, the
/// result is popped back to the caller.
class LocationSelectionScreen extends StatefulWidget {
  const LocationSelectionScreen({
    super.key,
    required this.title,
    required this.initialPoint,
    this.isPickup = true,
    this.mapsBaseUrl,
  });

  final String title;
  final LatLng initialPoint;
  final bool isPickup;

  /// Base URL for the Pulse Maps API (e.g. https://api.pulse.example.com).
  /// When omitted, searches are disabled and only manual pin placement works.
  final String? mapsBaseUrl;

  @override
  State<LocationSelectionScreen> createState() =>
      _LocationSelectionScreenState();
}

class _LocationSelectionScreenState extends State<LocationSelectionScreen> {
  late LatLng _point;
  final _searchController = TextEditingController();
  final List<MapSearchResult> _results = <MapSearchResult>[];
  bool _searching = false;
  String? _searchError;
  Timer? _debounce;
  String? _selectedLabel;
  int _searchRequestId = 0;

  @override
  void initState() {
    super.initState();
    _point = widget.initialPoint;
    _searchController.addListener(_onSearchChanged);
  }

  @override
  void dispose() {
    _debounce?.cancel();
    _searchController.dispose();
    super.dispose();
  }

  void _onSearchChanged() {
    _debounce?.cancel();
    _searchRequestId++;
    if (!_hasMapsUrl) {
      return;
    }
    final query = _searchController.text.trim();
    if (query.length < 3) {
      setState(() {
        _results.clear();
        _searchError = null;
        _selectedLabel = null;
        _searching = false;
      });
      return;
    }
    _debounce = Timer(const Duration(milliseconds: 350), _runSearch);
  }

  String? get _mapsBaseUrl {
    final suppliedUrl = widget.mapsBaseUrl?.trim();
    final configuredUrl = suppliedUrl != null && suppliedUrl.isNotEmpty
        ? suppliedUrl
        : PulseConfig.mapsApiUrl.trim();
    if (configuredUrl.isEmpty) return null;
    return configuredUrl.replaceFirst(RegExp(r'/+$'), '');
  }

  bool get _hasMapsUrl => _mapsBaseUrl != null;

  Future<void> _runSearch() async {
    final mapsBaseUrl = _mapsBaseUrl;
    if (mapsBaseUrl == null) return;
    final query = _searchController.text.trim();
    if (query.length < 3) return;
    final requestId = ++_searchRequestId;
    setState(() {
      _searching = true;
      _searchError = null;
    });
    try {
      final uri = Uri.parse(
        '$mapsBaseUrl/api/maps/search',
      ).replace(queryParameters: {'q': query, 'limit': '8'});
      final response = await http
          .get(uri)
          .timeout(
            const Duration(seconds: 10),
            onTimeout: () => throw TimeoutException(
              'Search timed out',
              const Duration(seconds: 10),
            ),
          );
      if (!mounted || requestId != _searchRequestId) return;
      if (response.statusCode == 200) {
        final data = jsonDecode(response.body) as Map<String, dynamic>;
        final rawResults = (data['results'] as List?) ?? <dynamic>[];
        final results = rawResults
            .map(
              (e) => MapSearchResult(
                id: (e['id'] as String?) ?? '',
                label: (e['label'] as String?) ?? query,
                latitude: (e['latitude'] as num?)?.toDouble() ?? 0,
                longitude: (e['longitude'] as num?)?.toDouble() ?? 0,
                source: e['source'] as String?,
                metadata:
                    (e['metadata'] as Map?)?.cast<String, dynamic>() ??
                    <String, dynamic>{},
              ),
            )
            .where(
              (result) =>
                  result.latitude.isFinite &&
                  result.longitude.isFinite &&
                  result.latitude >= -90 &&
                  result.latitude <= 90 &&
                  result.longitude >= -180 &&
                  result.longitude <= 180,
            )
            .toList(growable: false);
        setState(() {
          _results
            ..clear()
            ..addAll(results);
          _searchError = null;
        });
      } else {
        setState(() {
          _searchError = 'Search failed (${response.statusCode}).';
        });
      }
    } on TimeoutException {
      if (!mounted || requestId != _searchRequestId) return;
      setState(() {
        _searchError = 'Search timed out. Try again.';
      });
    } catch (e) {
      if (!mounted || requestId != _searchRequestId) return;
      setState(() {
        _searchError = 'Search unavailable: $e';
      });
    } finally {
      if (mounted && requestId == _searchRequestId) {
        setState(() => _searching = false);
      }
    }
  }

  void _onMapTap(LatLng tapped) {
    setState(() {
      _point = tapped;
      _selectedLabel = null;
    });
  }

  void _selectResult(MapSearchResult result) {
    setState(() {
      _point = LatLng(result.latitude, result.longitude);
      _searchController.text = result.label;
      _selectedLabel = result.label;
      _results.clear();
      _searchError = null;
    });
  }

  void _confirm(BuildContext context) {
    Navigator.of(context).pop(
      LocationSelectionResult(
        latitude: _point.latitude,
        longitude: _point.longitude,
        label: _selectedLabel,
        isPickup: widget.isPickup,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final isPickup = widget.isPickup;
    return Scaffold(
      appBar: AppBar(
        title: Text(widget.title),
        leading: IconButton(
          icon: const Icon(Icons.close_rounded),
          onPressed: () => Navigator.of(context).pop(),
        ),
        actions: [
          FilledButton(
            onPressed: () => _confirm(context),
            child: const Text('Confirm'),
          ),
        ],
      ),
      body: Column(
        children: [
          if (_hasMapsUrl) ...[
            Container(
              padding: const EdgeInsets.fromLTRB(16, 8, 16, 8),
              color: pulseCanvas,
              child: TextField(
                controller: _searchController,
                autofocus: true,
                textInputAction: TextInputAction.search,
                onSubmitted: (_) => _runSearch(),
                decoration: InputDecoration(
                  hintText: 'Search address, landmark, or area (Lagos)',
                  prefixIcon: const Icon(Icons.search_rounded, size: 20),
                  suffixIcon: _searchController.text.isEmpty
                      ? null
                      : IconButton(
                          icon: const Icon(Icons.close_rounded, size: 20),
                          onPressed: () {
                            _searchController.clear();
                            setState(() {
                              _results.clear();
                              _searchError = null;
                              _selectedLabel = null;
                            });
                          },
                        ),
                  filled: true,
                  fillColor: Colors.white,
                  contentPadding: const EdgeInsets.symmetric(vertical: 10),
                  border: OutlineInputBorder(
                    borderRadius: BorderRadius.circular(10),
                    borderSide: BorderSide.none,
                  ),
                  isDense: true,
                ),
              ),
            ),
            if (_searching) const LinearProgressIndicator(minHeight: 2),
            if (_searchError != null && _searchError!.isNotEmpty)
              Container(
                padding: const EdgeInsets.symmetric(
                  horizontal: 16,
                  vertical: 6,
                ),
                color: const Color(0xFFFDECEA),
                child: Row(
                  children: [
                    const Icon(
                      Icons.error_outline,
                      size: 16,
                      color: Color(0xFFB3261E),
                    ),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Text(
                        _searchError!,
                        style: const TextStyle(
                          color: Color(0xFFB3261E),
                          fontSize: 12,
                        ),
                      ),
                    ),
                  ],
                ),
              ),
            if (_results.isNotEmpty && _searchError == null)
              SizedBox(
                height: 200,
                child: ListView.separated(
                  itemCount: _results.length,
                  separatorBuilder: (_, _) => const Divider(height: 1),
                  itemBuilder: (context, i) {
                    final r = _results[i];
                    return ListTile(
                      dense: true,
                      title: Text(
                        r.label,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: const TextStyle(fontSize: 13),
                      ),
                      subtitle: Text(
                        '${r.latitude.toStringAsFixed(5)}, ${r.longitude.toStringAsFixed(5)}',
                        style: const TextStyle(color: pulseMuted, fontSize: 11),
                      ),
                      trailing: const Icon(
                        Icons.chevron_right,
                        size: 18,
                        color: pulseMuted,
                      ),
                      onTap: () => _selectResult(r),
                    );
                  },
                ),
              ),
          ],
          Expanded(
            child: PulseMap(
              height: double.infinity,
              initialCenter: _point,
              initialZoom: 15,
              markers: [
                PulseMapMarker(
                  id: isPickup ? 'pickup' : 'destination',
                  point: _point,
                  icon: isPickup
                      ? Icons.location_on_rounded
                      : Icons.flag_rounded,
                  color: isPickup ? pulseTeal : const Color(0xFFB3261E),
                  label:
                      _selectedLabel ?? (isPickup ? 'Pickup' : 'Destination'),
                ),
              ],
              onTap: _onMapTap,
              showAttribution: true,
              enabled: true,
            ),
          ),
          Container(
            padding: const EdgeInsets.all(18),
            decoration: BoxDecoration(
              color: Colors.white,
              boxShadow: [
                BoxShadow(
                  color: Colors.black.withValues(alpha: 0.06),
                  blurRadius: 8,
                  offset: const Offset(0, -2),
                ),
              ],
            ),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                Row(
                  children: [
                    Container(
                      width: 10,
                      height: 10,
                      decoration: BoxDecoration(
                        color: isPickup ? pulseTeal : const Color(0xFFB3261E),
                        shape: BoxShape.circle,
                      ),
                    ),
                    const SizedBox(width: 10),
                    Expanded(
                      child: Text(
                        widget.title,
                        style: const TextStyle(
                          fontWeight: FontWeight.w800,
                          fontSize: 15,
                        ),
                      ),
                    ),
                    Text(
                      '${_point.latitude.toStringAsFixed(5)}, ${_point.longitude.toStringAsFixed(5)}',
                      style: const TextStyle(
                        color: pulseMuted,
                        fontSize: 12,
                        fontFamily: 'monospace',
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 8),
                const Text(
                  'Tap the map to move the pin. Confirm to save coordinates.',
                  style: TextStyle(color: pulseMuted, fontSize: 12),
                ),
                const SizedBox(height: 12),
                SizedBox(
                  width: double.infinity,
                  child: OutlinedButton.icon(
                    onPressed: () => _confirm(context),
                    icon: const Icon(Icons.done_rounded, size: 18),
                    label: const Text('Confirm location'),
                  ),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}
