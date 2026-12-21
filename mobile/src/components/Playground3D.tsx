import React, { useEffect, useRef } from "react";
import { PanResponder, StyleSheet, View } from "react-native";
import { GLView, ExpoWebGLRenderingContext } from "expo-gl";
import * as Haptics from "expo-haptics";
import * as THREE from "three";

export type RelicKind = "knot" | "prism" | "rings";
export type FinishKind = "chrome" | "neon" | "gold" | "wire";

interface Playground3DProps {
  relic: RelicKind;
  finish: FinishKind;
  burstTrigger: number;
  implodeTrigger: number;
  onVelocity?: (v: number) => void;
}

const FINISH_CONFIG: Record<
  FinishKind,
  { color: number; emissive: number; metalness: number; roughness: number; wire: boolean }
> = {
  chrome: { color: 0xd0d8e8, emissive: 0x162038, metalness: 0.96, roughness: 0.12, wire: false },
  neon: { color: 0x00f5a0, emissive: 0x00a8ff, metalness: 0.45, roughness: 0.22, wire: false },
  gold: { color: 0xffc857, emissive: 0x703400, metalness: 0.94, roughness: 0.18, wire: false },
  wire: { color: 0xff4d8d, emissive: 0xff4d8d, metalness: 0.3, roughness: 0.2, wire: true },
};

export function Playground3D({
  relic,
  finish,
  burstTrigger,
  implodeTrigger,
  onVelocity,
}: Playground3DProps) {
  const stRef = useRef({
    rotX: 0.2,
    rotY: 0.4,
    velX: 0.005,
    velY: 0.014,
    dragging: false,
    lastX: 0,
    lastY: 0,
    scatter: 0,
    targetScatter: 0,
    pulse: 0,
    relic,
    finish,
  });

  const lastBurst = useRef(burstTrigger);
  const lastImplode = useRef(implodeTrigger);
  const rafRef = useRef<number | null>(null);
  const meshesRef = useRef<{
    knot?: THREE.Group;
    prism?: THREE.Group;
    rings?: THREE.Group;
    coreMat?: THREE.MeshStandardMaterial;
  }>({});

  useEffect(() => {
    stRef.current.relic = relic;
    const { knot, prism, rings } = meshesRef.current;
    if (knot) knot.visible = relic === "knot";
    if (prism) prism.visible = relic === "prism";
    if (rings) rings.visible = relic === "rings";
  }, [relic]);

  useEffect(() => {
    stRef.current.finish = finish;
    const mat = meshesRef.current.coreMat;
    if (mat) {
      const cfg = FINISH_CONFIG[finish];
      mat.color.setHex(cfg.color);
      mat.emissive.setHex(cfg.emissive);
      mat.metalness = cfg.metalness;
      mat.roughness = cfg.roughness;
      mat.wireframe = cfg.wire;
    }
  }, [finish]);

  useEffect(() => {
    if (burstTrigger !== lastBurst.current) {
      lastBurst.current = burstTrigger;
      stRef.current.targetScatter = 1.8;
      stRef.current.velY += 0.22;
      stRef.current.velX += 0.08;
      stRef.current.pulse = 1;
    }
  }, [burstTrigger]);

  useEffect(() => {
    if (implodeTrigger !== lastImplode.current) {
      lastImplode.current = implodeTrigger;
      stRef.current.targetScatter = -0.35;
      stRef.current.velY -= 0.16;
      stRef.current.pulse = 1;
    }
  }, [implodeTrigger]);

  useEffect(() => {
    return () => {
      if (rafRef.current !== null) cancelAnimationFrame(rafRef.current);
    };
  }, []);

  const panResponder = useRef(
    PanResponder.create({
      onStartShouldSetPanResponder: () => true,
      onMoveShouldSetPanResponder: () => true,
      onPanResponderGrant: (e) => {
        stRef.current.dragging = true;
        stRef.current.lastX = e.nativeEvent.pageX;
        stRef.current.lastY = e.nativeEvent.pageY;
      },
      onPanResponderMove: (e) => {
        const dx = e.nativeEvent.pageX - stRef.current.lastX;
        const dy = e.nativeEvent.pageY - stRef.current.lastY;
        stRef.current.lastX = e.nativeEvent.pageX;
        stRef.current.lastY = e.nativeEvent.pageY;
        stRef.current.rotY += dx * 0.015;
        stRef.current.rotX += dy * 0.015;
        stRef.current.velY = dx * 0.008;
        stRef.current.velX = dy * 0.008;
      },
      onPanResponderRelease: (_e, g) => {
        stRef.current.dragging = false;
        if (Math.abs(g.dx) < 6 && Math.abs(g.dy) < 6) {
          stRef.current.targetScatter = stRef.current.targetScatter > 0.5 ? 0 : 1.1;
          stRef.current.pulse = 1;
          Haptics.impactAsync(Haptics.ImpactFeedbackStyle.Heavy).catch(() => {});
        }
      },
    })
  ).current;

  const onContextCreate = (gl: ExpoWebGLRenderingContext) => {
    const w = gl.drawingBufferWidth;
    const h = gl.drawingBufferHeight;
    const canvasShim = {
      width: w,
      height: h,
      style: {},
      addEventListener: () => {},
      removeEventListener: () => {},
      clientHeight: h,
      getContext: () => gl,
    };
    const renderer = new THREE.WebGLRenderer({
      canvas: canvasShim as unknown as HTMLCanvasElement,
      context: gl as unknown as WebGLRenderingContext,
      antialias: true,
      alpha: true,
    });
    renderer.setSize(w, h, false);
    renderer.setClearColor(0x000000, 0);

    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera(42, w / h, 0.1, 100);
    camera.position.z = 5.4;

    scene.add(new THREE.AmbientLight(0x556688, 0.9));
    const l1 = new THREE.PointLight(0x00f5a0, 8, 20);
    l1.position.set(4, 3, 4);
    const l2 = new THREE.PointLight(0xff4d8d, 7, 20);
    l2.position.set(-4, -3, 3);
    const l3 = new THREE.DirectionalLight(0xffffff, 1.8);
    l3.position.set(0, 5, 5);
    scene.add(l1, l2, l3);

    const cfg = FINISH_CONFIG[stRef.current.finish];
    const coreMat = new THREE.MeshStandardMaterial({
      color: cfg.color,
      emissive: cfg.emissive,
      emissiveIntensity: 0.45,
      metalness: cfg.metalness,
      roughness: cfg.roughness,
      wireframe: cfg.wire,
    });

    const stage = new THREE.Group();
    scene.add(stage);

    // 1. Chrono Knot
    const knotGroup = new THREE.Group();
    const knotMesh = new THREE.Mesh(new THREE.TorusKnotGeometry(0.95, 0.26, 140, 24), coreMat);
    const gyro = new THREE.Mesh(
      new THREE.TorusGeometry(1.75, 0.025, 16, 90),
      new THREE.MeshBasicMaterial({ color: 0xffffff, transparent: true, opacity: 0.28 })
    );
    knotGroup.add(knotMesh, gyro);
    knotGroup.visible = stRef.current.relic === "knot";
    stage.add(knotGroup);

    // 2. Prism Core
    const prismGroup = new THREE.Group();
    const ico = new THREE.Mesh(new THREE.IcosahedronGeometry(1.18, 1), coreMat);
    const cage = new THREE.Mesh(
      new THREE.IcosahedronGeometry(1.58, 0),
      new THREE.MeshBasicMaterial({ color: 0x00d9f5, wireframe: true, transparent: true, opacity: 0.35 })
    );
    prismGroup.add(ico, cage);
    prismGroup.visible = stRef.current.relic === "prism";
    stage.add(prismGroup);

    // 3. Quantum Rings
    const ringsGroup = new THREE.Group();
    const r1 = new THREE.Mesh(new THREE.TorusGeometry(1.4, 0.11, 20, 80), coreMat);
    const r2 = new THREE.Mesh(new THREE.TorusGeometry(1.02, 0.09, 20, 80), coreMat);
    r2.rotation.x = Math.PI / 2;
    const r3 = new THREE.Mesh(new THREE.TorusGeometry(0.65, 0.08, 20, 80), coreMat);
    r3.rotation.y = Math.PI / 2;
    ringsGroup.add(r1, r2, r3);
    ringsGroup.visible = stRef.current.relic === "rings";
    stage.add(ringsGroup);

    // Swarm of 28 interactive octahedral satellites
    const swarm: { mesh: THREE.Mesh; base: THREE.Vector3; phase: number }[] = [];
    const swarmMat = new THREE.MeshStandardMaterial({
      color: 0xffffff,
      emissive: 0x6c63ff,
      emissiveIntensity: 0.7,
      metalness: 0.8,
      roughness: 0.2,
    });
    const octGeo = new THREE.OctahedronGeometry(0.095, 0);
    for (let i = 0; i < 28; i++) {
      const m = new THREE.Mesh(octGeo, swarmMat);
      const phi = Math.acos(1 - (2 * (i + 0.5)) / 28);
      const theta = Math.PI * (1 + Math.sqrt(5)) * i;
      const rad = 2.0 + (i % 3) * 0.22;
      const base = new THREE.Vector3(
        rad * Math.sin(phi) * Math.cos(theta),
        rad * Math.sin(phi) * Math.sin(theta),
        rad * Math.cos(phi)
      );
      m.position.copy(base);
      stage.add(m);
      swarm.push({ mesh: m, base, phase: i * 0.45 });
    }

    meshesRef.current = { knot: knotGroup, prism: prismGroup, rings: ringsGroup, coreMat };
    let tick = 0;

    const animate = () => {
      rafRef.current = requestAnimationFrame(animate);
      const st = stRef.current;
      tick += 1;

      if (!st.dragging) {
        st.rotY += st.velY;
        st.rotX += st.velX;
        st.velY *= 0.975;
        st.velX *= 0.975;
        if (Math.abs(st.velY) < 0.005) st.velY = 0.007;
      }

      st.scatter += (st.targetScatter - st.scatter) * 0.08;
      st.targetScatter *= 0.96;
      st.pulse *= 0.9;

      const t = Date.now() * 0.001;
      stage.rotation.set(st.rotX, st.rotY, 0);
      const s = 1 + st.pulse * 0.16;
      stage.scale.setScalar(s);

      gyro.rotation.x = t * 0.9;
      cage.rotation.y = -t * 0.7;
      r1.rotation.z = t * 0.8;
      r2.rotation.y = t * 1.1;
      r3.rotation.x = t * 1.4;

      for (const item of swarm) {
        const mult = 1 + st.scatter + Math.sin(t * 2 + item.phase) * 0.08;
        item.mesh.position.copy(item.base).multiplyScalar(Math.max(0.35, mult));
        item.mesh.rotation.x += 0.04;
        item.mesh.rotation.y += 0.03;
      }

      if (onVelocity && tick % 8 === 0) {
        onVelocity(Math.min(999, Math.round((Math.abs(st.velX) + Math.abs(st.velY)) * 1200)));
      }

      renderer.render(scene, camera);
      gl.endFrameEXP();
    };
    animate();
  };

  return (
    <View style={styles.container} {...panResponder.panHandlers}>
      <GLView style={styles.gl} onContextCreate={onContextCreate} />
    </View>
  );
}

const styles = StyleSheet.create({
  container: { flex: 1, width: "100%" },
  gl: { flex: 1 },
});
