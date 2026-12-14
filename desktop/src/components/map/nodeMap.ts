// The node map: a small MapLibre scene drawn entirely from data that ships
// with the app. Nothing is fetched, so the map looks the same offline, behind
// a firewall and before the first connection. Coastlines come from Natural
// Earth (public domain) through the world-atlas package. Borders and country
// names are deliberately left out: the map only has to say "where".
import { Map as MapLibre, Marker, setWorkerUrl, type StyleSpecification } from "maplibre-gl";
import workerUrl from "maplibre-gl/dist/maplibre-gl-worker.mjs?worker&url";
import "maplibre-gl/dist/maplibre-gl.css";
import { feature, mesh } from "topojson-client";
import type { Topology, GeometryCollection } from "topojson-specification";
import land from "world-atlas/land-50m.json";

setWorkerUrl(workerUrl);

export interface MapPalette {
  sea: string;
  land: string;
  shore: string;
}

export interface MapStation {
  /** Stable key, usually the city label. */
  id: string;
  name: string;
  lon: number;
  lat: number;
  count: number;
}

const topology = land as unknown as Topology;
type Ring = number[][];
// Natural Earth stores a shape that crosses the date line with longitudes
// jumping between +180 and -180. Drawn as-is that jump becomes a stroke across
// the whole map, so every ring is made continuous first.
function unwrap(ring: Ring, start = ring[0][0]): Ring {
  let last = start;
  return ring.map(([lon, lat]) => {
    last = lon + 360 * Math.round((last - lon) / 360);
    return [last, lat];
  });
}
const landShape = feature(topology, topology.objects.land as GeometryCollection) as unknown as {
  features: { geometry: { type: string; coordinates: Ring[] | Ring[][] } }[];
};
const landFeature = {
  type: "Feature" as const,
  properties: {},
  geometry: {
    type: "MultiPolygon" as const,
    coordinates: landShape.features.flatMap(({ geometry }) =>
      (geometry.type === "Polygon" ? [geometry.coordinates as Ring[]] : (geometry.coordinates as Ring[][]))
        .map(polygon => polygon.map(ring => unwrap(ring, polygon[0][0][0]))),
    ),
  },
};
// The shoreline is drawn from the shared arcs rather than from the polygons,
// so tile clipping never adds a stroke along a tile edge.
const shoreline = {
  type: "Feature" as const,
  properties: {},
  geometry: {
    type: "MultiLineString" as const,
    coordinates: (mesh(topology, topology.objects.land as GeometryCollection).coordinates as Ring[]).map(line => unwrap(line)),
  },
};

function style(palette: MapPalette): StyleSpecification {
  return {
    version: 8,
    sources: {
      land: { type: "geojson", data: landFeature as never },
      shore: { type: "geojson", data: shoreline as never },
    },
    layers: [
      { id: "sea", type: "background", paint: { "background-color": palette.sea } },
      { id: "land", type: "fill", source: "land", paint: { "fill-color": palette.land, "fill-antialias": true } },
      { id: "shore", type: "line", source: "shore", layout: { "line-join": "round", "line-cap": "round" }, paint: { "line-color": palette.shore, "line-width": 1 } },
    ],
  };
}

export function webglAvailable(): boolean {
  try {
    const canvas = document.createElement("canvas");
    return !!(canvas.getContext("webgl2") || canvas.getContext("webgl"));
  } catch {
    return false;
  }
}

export interface NodeMapHandle {
  setStations(stations: MapStation[], selectedId: string | null, active: boolean): void;
  setPalette(palette: MapPalette): void;
  focus(id: string | null): void;
  fitAll(): void;
  zoomBy(delta: number): void;
  destroy(): void;
}

export function createNodeMap(
  container: HTMLElement,
  options: { palette: MapPalette; onSelect?: (id: string) => void; wheelZoom?: boolean; padding?: number },
): NodeMapHandle {
  const map = new MapLibre({
    container,
    style: style(options.palette),
    center: [105, 28],
    zoom: 1.2,
    minZoom: -1,
    maxZoom: 6,
    renderWorldCopies: true,
    attributionControl: false,
    dragRotate: false,
    pitchWithRotate: false,
    touchPitch: false,
    scrollZoom: options.wheelZoom ?? true,
    fadeDuration: 0,
  });
  map.touchZoomRotate.disableRotation();
  map.keyboard.disableRotation();

  let stations: MapStation[] = [];
  const markers = new Map<string, { marker: Marker; el: HTMLButtonElement }>();
  const padding = options.padding ?? 56;

  function element(station: MapStation) {
    const el = document.createElement("button");
    el.type = "button";
    el.className = "node-pin";
    el.innerHTML = '<span class="node-pin-dot"></span><span class="node-pin-label"></span>';
    el.addEventListener("click", event => {
      event.stopPropagation();
      options.onSelect?.(station.id);
    });
    return el;
  }

  return {
    setStations(next, selectedId, active) {
      stations = next;
      const seen = new Set<string>();
      for (const station of next) {
        seen.add(station.id);
        let entry = markers.get(station.id);
        if (!entry) {
          const el = element(station);
          entry = { el, marker: new Marker({ element: el, anchor: "center" }).setLngLat([station.lon, station.lat]).addTo(map) };
          markers.set(station.id, entry);
        }
        entry.marker.setLngLat([station.lon, station.lat]);
        entry.el.classList.toggle("selected", station.id === selectedId);
        entry.el.classList.toggle("active", station.id === selectedId && active);
        entry.el.setAttribute("aria-label", station.name);
        entry.el.setAttribute("aria-pressed", String(station.id === selectedId));
        (entry.el.lastElementChild as HTMLElement).textContent = station.name;
        entry.el.style.zIndex = station.id === selectedId ? "2" : "1";
      }
      for (const [id, entry] of markers) {
        if (!seen.has(id)) {
          entry.marker.remove();
          markers.delete(id);
        }
      }
    },
    setPalette(palette) {
      map.setStyle(style(palette));
    },
    focus(id) {
      const station = stations.find(item => item.id === id);
      if (station) map.easeTo({ center: [station.lon, station.lat], zoom: Math.max(map.getZoom(), 2.6), duration: 700 });
    },
    fitAll() {
      if (!stations.length) return;
      // Unwrap longitudes around the densest side of the date line so a set
      // such as Tokyo + Los Angeles is framed across the Pacific, not around
      // the whole globe.
      const lons = stations.map(item => item.lon);
      const shifted = lons.map(lon => (lon < 0 ? lon + 360 : lon));
      const span = (values: number[]) => Math.max(...values) - Math.min(...values);
      const use = span(shifted) < span(lons) ? shifted : lons;
      const lats = stations.map(item => item.lat);
      map.fitBounds(
        [[Math.min(...use), Math.min(...lats)], [Math.max(...use), Math.max(...lats)]],
        { padding, maxZoom: 3.2, duration: 0 },
      );
    },
    zoomBy(delta) {
      map.easeTo({ zoom: map.getZoom() + delta, duration: 220 });
    },
    destroy() {
      for (const entry of markers.values()) entry.marker.remove();
      markers.clear();
      map.remove();
    },
  };
}
