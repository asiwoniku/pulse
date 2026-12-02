/// Reusable Pulse map component built on MapLibre GL JS for the partner web dashboard.
///
/// Renders a vector map with OpenStreetMap attribution, an initial Lagos camera
/// position, and optional pickup/destination markers plus a route polyline.
///
/// Tiles/styles come from the Pulse maps configuration. Development uses a
/// MapLibre demo style; production must use a Pulse-owned or properly licensed
/// tile source. The component never exposes service credentials to the browser.
import { useEffect, useRef, useState, type CSSProperties } from 'react'
import { Map as MapboxMap, Marker as MapboxMarker, setWorkerUrl } from 'maplibre-gl'
import mapWorkerUrl from 'maplibre-gl/dist/maplibre-gl-worker.mjs?url'
import 'maplibre-gl/dist/maplibre-gl.css'

export interface PulseMapMarker {
  id: string
  lat: number
  lng: number
  label?: string
  color?: string
}

export interface PulseMapRoute {
  coordinates: [number, number][] // [lng, lat] GeoJSON order
  color?: string
  width?: number
}

export interface PulseMapProps {
  width?: string | number
  height?: string | number
  center?: [number, number] // [lng, lat]
  zoom?: number
  markers?: PulseMapMarker[]
  route?: PulseMapRoute
  onClick?: (lngLat: { lng: number; lat: number }) => void
  className?: string
  style?: CSSProperties
  attribution?: boolean
}

const LAGOS_CENTER: [number, number] = [3.3792, 6.5244] // [lng, lat]
const DEFAULT_ZOOM = 11

// Development-only MapLibre demo style. Production must use a Pulse-owned or
// properly licensed tile source configured via environment variables.
const DEVELOPMENT_STYLE =
  'https://demotiles.maplibre.org/style.json'
const MAP_STYLE =
  import.meta.env.VITE_MAP_STYLE_URL || (import.meta.env.DEV ? DEVELOPMENT_STYLE : '')

setWorkerUrl(mapWorkerUrl)

export function PulseMap({
  width = '100%',
  height = '350px',
  center = LAGOS_CENTER,
  zoom = DEFAULT_ZOOM,
  markers = [],
  route,
  onClick,
  className,
  style,
  attribution = true,
}: PulseMapProps) {
  const mapRef = useRef<HTMLDivElement>(null)
  const mapInstanceRef = useRef<MapboxMap | null>(null)
  const markerInstancesRef = useRef(new Map<string, MapboxMarker>())
  const [mapReady, setMapReady] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    if (!mapRef.current) return
    if (mapInstanceRef.current) return
    if (!MAP_STYLE) {
      setError('Configure VITE_MAP_STYLE_URL to enable maps.')
      return
    }

    try {
      const map = new MapboxMap({
        container: mapRef.current,
        style: MAP_STYLE,
        center,
        zoom,
        attributionControl: attribution ? {} : false,
      })

      mapInstanceRef.current = map

      map.on('load', () => {
        setMapReady(true)
        _updateMarkers(map, markers, markerInstancesRef.current)
        if (route) _addRoute(map, route)
      })

      map.on('error', (e) => {
        setError(e.error?.message ?? 'Map failed to load')
      })

      map.on('click', (e) => {
        if (onClick) {
          onClick({ lng: e.lngLat.lng, lat: e.lngLat.lat })
        }
      })

      return () => {
        markerInstancesRef.current.forEach((marker) => marker.remove())
        markerInstancesRef.current.clear()
        map.remove()
        mapInstanceRef.current = null
        setMapReady(false)
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Map failed to initialize')
    }
  }, [])

  useEffect(() => {
    const map = mapInstanceRef.current
    if (!map || !mapReady) return
    _updateMarkers(map, markers, markerInstancesRef.current)
  }, [markers, mapReady])

  useEffect(() => {
    const map = mapInstanceRef.current
    if (!map || !mapReady) return
    _addRoute(map, route)
  }, [route, mapReady])

  if (error) {
    return (
      <div
        className={className}
        style={{
          width,
          height,
          borderRadius: 8,
          background: '#f4f7f5',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          ...style,
        }}
      >
        <div style={{ textAlign: 'center', color: '#74858a' }}>
          <div style={{ fontSize: 32, marginBottom: 8 }}>{'🗺'}</div>
          <div style={{ fontWeight: 700 }}>Map unavailable</div>
          <div style={{ fontSize: 11, marginTop: 4 }}>{error}</div>
        </div>
      </div>
    )
  }

  return (
    <div
      className={className}
      style={{
        width,
        height,
        borderRadius: 8,
        overflow: 'hidden',
        ...style,
      }}
    >
      <div ref={mapRef} style={{ width: '100%', height: '100%' }} />
    </div>
  )
}

function _updateMarkers(
  map: MapboxMap,
  markers: PulseMapMarker[],
  instances: Map<string, MapboxMarker>,
) {
  const desiredIds = new Set(markers.map((marker) => marker.id))
  for (const [id, instance] of instances) {
    if (!desiredIds.has(id)) {
      instance.remove()
      instances.delete(id)
    }
  }

  for (const marker of markers) {
    const existing = instances.get(marker.id)
    if (existing) {
      existing.setLngLat([marker.lng, marker.lat])
      existing.getElement().style.backgroundColor = marker.color ?? '#176b64'
      existing.getElement().title = marker.label ?? ''
      continue
    }

    const el = document.createElement('div')
    el.style.width = '28px'
    el.style.height = '28px'
    el.style.borderRadius = '6px'
    el.style.border = '2px solid white'
    el.style.backgroundColor = marker.color ?? '#176b64'
    el.style.display = 'flex'
    el.style.alignItems = 'center'
    el.style.justifyContent = 'center'
    el.setAttribute('title', marker.label ?? '')

    const instance = new MapboxMarker({ element: el, anchor: 'bottom' })
      .setLngLat([marker.lng, marker.lat])
      .addTo(map)
    instances.set(marker.id, instance)
  }
}

function _addRoute(map: MapboxMap, route?: PulseMapRoute) {
  const layerId = 'pulse-route'
  const sourceId = 'pulse-route-source'
  const source = map.getSource(sourceId)

  if (!route) {
    if (map.getLayer(layerId)) map.removeLayer(layerId)
    if (source) map.removeSource(sourceId)
    return
  }

  const data = {
    type: 'FeatureCollection' as const,
    features: [
      {
        type: 'Feature' as const,
        properties: {},
        geometry: {
          type: 'LineString' as const,
          coordinates: route.coordinates,
        },
      },
    ],
  }

  if (source && 'setData' in source && typeof source.setData === 'function') {
    source.setData(data)
    return
  }

  map.addSource(sourceId, {
    type: 'geojson',
    data,
  })

  map.addLayer({
    id: layerId,
    type: 'line',
    source: sourceId,
    paint: {
      'line-color': route.color ?? '#14958e',
      'line-width': route.width ?? 3,
      'line-opacity': 0.7,
      'line-dasharray': [6, 6],
    },
  })
}