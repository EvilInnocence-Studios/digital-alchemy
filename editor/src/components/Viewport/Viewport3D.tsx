import { useEffect, useRef, useState } from "react";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";
import { useEditorStore } from "../../store/useEditorStore";

function disposeSceneGroup(root: THREE.Object3D) {
  root.traverse((obj) => {
    const mesh = obj as THREE.Mesh;
    if (mesh.geometry) {
      mesh.geometry.dispose();
    }
    if (mesh.material) {
      const mats = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
      for (const m of mats) {
        m.dispose();
      }
    }
  });
}

export function Viewport3D() {
  const glbBuffer = useEditorStore((s) => s.glbBuffer);
  const glbRevision = useEditorStore((s) => s.glbRevision);
  const cacheStats = useEditorStore((s) => s.cacheStats);
  const previewFullscreen = useEditorStore((s) => s.previewFullscreen);
  const setPreviewFullscreen = useEditorStore((s) => s.setPreviewFullscreen);

  const mountRef = useRef<HTMLDivElement>(null);
  const [wireframe, setWireframe] = useState(false);
  const [showGrid, setShowGrid] = useState(true);
  const [sceneStatsText, setSceneStatsText] = useState("Drag to orbit · Scroll to zoom");

  const sceneRef = useRef<THREE.Scene | null>(null);
  const cameraRef = useRef<THREE.PerspectiveCamera | null>(null);
  const controlsRef = useRef<OrbitControls | null>(null);
  const modelRootRef = useRef<THREE.Group | null>(null);
  const gridRef = useRef<THREE.GridHelper | null>(null);
  const wireframeRef = useRef(wireframe);
  wireframeRef.current = wireframe;

  // Initialize Three.js WebGLRenderer, studio lighting, OrbitControls, and ResizeObserver.
  useEffect(() => {
    const container = mountRef.current;
    if (!container) return;

    const scene = new THREE.Scene();
    scene.background = new THREE.Color(0x0b0e14);

    const camera = new THREE.PerspectiveCamera(48, 1, 0.2, 4000);
    camera.position.set(70, 52, 70);

    const renderer = new THREE.WebGLRenderer({
      antialias: true,
      powerPreference: "high-performance",
    });
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 1.15;
    renderer.outputColorSpace = THREE.SRGBColorSpace;
    renderer.domElement.style.display = "block";
    renderer.domElement.style.width = "100%";
    renderer.domElement.style.height = "100%";
    container.appendChild(renderer.domElement);

    const controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = true;
    controls.dampingFactor = 0.08;
    controls.maxDistance = 3000;
    controls.target.set(0, 12, 0);

    // Balanced studio 3-point + sky/ground hemisphere lighting.
    const hemi = new THREE.HemisphereLight(0xdce9ff, 0x262e3d, 1.15);
    scene.add(hemi);
    const keyLight = new THREE.DirectionalLight(0xfff5e4, 1.9);
    keyLight.position.set(120, 180, 95);
    scene.add(keyLight);
    const fillLight = new THREE.DirectionalLight(0x8bb6ff, 0.75);
    fillLight.position.set(-100, 70, -110);
    scene.add(fillLight);

    const grid = new THREE.GridHelper(240, 24, 0x35435a, 0x1b2230);
    scene.add(grid);

    const modelRoot = new THREE.Group();
    scene.add(modelRoot);

    sceneRef.current = scene;
    cameraRef.current = camera;
    controlsRef.current = controls;
    modelRootRef.current = modelRoot;
    gridRef.current = grid;

    const resize = () => {
      const w = Math.max(1, container.clientWidth);
      const h = Math.max(1, container.clientHeight);
      camera.aspect = w / h;
      camera.updateProjectionMatrix();
      renderer.setSize(w, h, false);
    };
    resize();

    const ro = new ResizeObserver(resize);
    ro.observe(container);

    let rafId = 0;
    const animate = () => {
      rafId = requestAnimationFrame(animate);
      controls.update();
      renderer.render(scene, camera);
    };
    animate();

    return () => {
      cancelAnimationFrame(rafId);
      ro.disconnect();
      controls.dispose();
      disposeSceneGroup(modelRoot);
      grid.geometry.dispose();
      (grid.material as THREE.Material).dispose();
      renderer.dispose();
      renderer.domElement.remove();
      sceneRef.current = null;
      cameraRef.current = null;
      controlsRef.current = null;
      modelRootRef.current = null;
      gridRef.current = null;
    };
  }, []);

  // Toggle ground grid visibility.
  useEffect(() => {
    if (gridRef.current) {
      gridRef.current.visible = showGrid;
    }
  }, [showGrid]);

  // Toggle wireframe mode across all loaded meshes.
  useEffect(() => {
    const root = modelRootRef.current;
    if (!root) return;
    root.traverse((obj) => {
      const mesh = obj as THREE.Mesh;
      if (!mesh.isMesh || !mesh.material) return;
      const mats = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
      for (const mat of mats) {
        if ("wireframe" in mat) {
          (mat as THREE.MeshStandardMaterial).wireframe = wireframe;
        }
      }
    });
  }, [wireframe]);

  // Load new GLB binary offline into Three.js scene & auto-frame camera.
  useEffect(() => {
    if (!glbBuffer || !modelRootRef.current || !cameraRef.current || !controlsRef.current) {
      return;
    }
    const loader = new GLTFLoader();
    const modelRoot = modelRootRef.current;
    const camera = cameraRef.current;
    const controls = controlsRef.current;

    loader.parse(
      glbBuffer.slice(0),
      "",
      (gltf) => {
        disposeSceneGroup(modelRoot);
        modelRoot.clear();
        modelRoot.add(gltf.scene);

        let meshCount = 0;
        let triCount = 0;
        gltf.scene.traverse((obj) => {
          const mesh = obj as THREE.Mesh;
          if (!mesh.isMesh) return;
          meshCount += 1;
          const idx = mesh.geometry.getIndex();
          const pos = mesh.geometry.getAttribute("position");
          if (idx) triCount += Math.floor(idx.count / 3);
          else if (pos) triCount += Math.floor(pos.count / 3);

          const mats = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
          for (const mat of mats) {
            if ("wireframe" in mat) {
              (mat as THREE.MeshStandardMaterial).wireframe = wireframeRef.current;
            }
          }
        });

        const box = new THREE.Box3().setFromObject(gltf.scene);
        if (!box.isEmpty()) {
          const center = box.getCenter(new THREE.Vector3());
          const size = box.getSize(new THREE.Vector3());
          const radius = Math.max(2, size.length() * 0.5);
          controls.target.copy(center);
          camera.near = Math.max(0.05, radius * 0.002);
          camera.far = Math.max(2000, radius * 30);
          camera.updateProjectionMatrix();
          camera.position.set(
            center.x + radius * 1.15,
            center.y + radius * 0.72,
            center.z + radius * 1.15,
          );
          controls.update();
        }
        setSceneStatsText(
          `${meshCount} meshes · ${triCount.toLocaleString()} tris · Orbit & zoom`,
        );
      },
      (err) => {
        setSceneStatsText(
          `Preview error: ${err instanceof Error ? err.message : String(err)}`,
        );
      },
    );
  }, [glbBuffer, glbRevision]);

  const cacheText = cacheStats
    ? `Nodes: ${cacheStats.nodesExecuted} · Cache: ${cacheStats.cacheHits} (L2: ${cacheStats.l2CacheHits})`
    : "Cache: —";

  return (
    <div className="viewport-box">
      <div className="viewport-mount" ref={mountRef} />
      <div className="vp-actions">
        <button
          type="button"
          className={`vp-mode-btn${showGrid ? " active" : ""}`}
          title="Toggle reference ground grid"
          onClick={() => setShowGrid((v) => !v)}
        >
          Grid
        </button>
        <button
          type="button"
          className={`vp-mode-btn${wireframe ? " active" : ""}`}
          title="Toggle wireframe shading"
          onClick={() => setWireframe((v) => !v)}
        >
          Wire
        </button>
        <button
          id="vpFullscreenBtn"
          type="button"
          className={`vp-mode-btn${previewFullscreen ? " active" : ""}`}
          aria-pressed={previewFullscreen}
          title={
            previewFullscreen
              ? "Return to split node editor and preview (Esc)"
              : "Switch 3D preview to full screen"
          }
          onClick={() => setPreviewFullscreen(!previewFullscreen)}
        >
          <svg
            width="13"
            height="13"
            viewBox="0 0 16 16"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.6"
            strokeLinecap="round"
            strokeLinejoin="round"
          >
            {previewFullscreen ? (
              <path d="M6 2v4H2M10 2v4h4M6 14v-4H2M10 14v-4h4" />
            ) : (
              <path d="M2 6V2h4M14 6V2h-4M2 10v4h4M14 10v4h-4" />
            )}
          </svg>
          <span>{previewFullscreen ? "Split View" : "Full Screen"}</span>
        </button>
      </div>
      <div className="vp-overlay">
        <span>{sceneStatsText}</span>
        <span>{cacheText}</span>
      </div>
    </div>
  );
}
