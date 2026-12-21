import React, { useEffect, useRef } from "react";
import { PanResponder, StyleSheet, View } from "react-native";
import { GLView, ExpoWebGLRenderingContext } from "expo-gl";
import * as Haptics from "expo-haptics";
import * as THREE from "three";

interface VitalsScene3DProps {
  accentColor: string;
  pulseTrigger: number;
  height?: number;
}

export function VitalsScene3D({
  accentColor,
  pulseTrigger,
  height = 250,
}: VitalsScene3DProps) {
  const stRef = useRef({
    rotX: 0.38,
    rotY: 0.25,
    velX: 0.002,
    velY: 0.009,
    dragging: false,
    lastX: 0,
    lastY: 0,
    pulse: 0,
    accent: accentColor,
  });

  const lastPulse = useRef(pulseTrigger);
  const rafRef = useRef<number | null>(null);

  useEffect(() => {
    stRef.current.accent = accentColor;
  }, [accentColor]);

  useEffect(() => {
    if (pulseTrigger !== lastPulse.current) {
      lastPulse.current = pulseTrigger;
      stRef.current.pulse = 1;
      stRef.current.velY += 0.14;
    }
  }, [pulseTrigger]);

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
        stRef.current.rotY += dx * 0.013;
        stRef.current.rotX = Math.max(-1.2, Math.min(1.2, stRef.current.rotX + dy * 0.012));
        stRef.current.velY = dx * 0.005;
        stRef.current.velX = dy * 0.004;
      },
      onPanResponderRelease: (_e, g) => {
        stRef.current.dragging = false;
        if (Math.abs(g.dx) < 6 && Math.abs(g.dy) < 6) {
          stRef.current.pulse = 1;
          stRef.current.velY += 0.12;
          Haptics.impactAsync(Haptics.ImpactFeedbackStyle.Medium).catch(() => {});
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
    const camera = new THREE.PerspectiveCamera(38, w / h, 0.1, 100);
    camera.position.z = 5.4;

    scene.add(new THREE.AmbientLight(0x8899bb, 1.0));
    const key = new THREE.DirectionalLight(0xffffff, 2.0);
    key.position.set(4, 5, 6);
    const rim = new THREE.PointLight(0x00f5a0, 5.5, 18);
    rim.position.set(-3, 2, 3);
    const fill = new THREE.PointLight(0xff4d8d, 4.5, 16);
    fill.position.set(3, -2, 2);
    scene.add(key, rim, fill);

    const root = new THREE.Group();
    scene.add(root);

    // 4 Concentric biometric goal rings
    const ringSpecs = [
      { r: 1.72, tube: 0.085, color: 0x00f5a0, rx: 0.15, ry: 0.0 }, // Steps
      { r: 1.36, tube: 0.075, color: 0xff4d8d, rx: 0.45, ry: 0.2 }, // Calories
      { r: 1.02, tube: 0.068, color: 0x00d9f5, rx: -0.35, ry: 0.5 }, // Distance
      { r: 0.72, tube: 0.06, color: 0xffb800, rx: 0.7, ry: -0.4 }, // Sleep
    ];

    const rings = ringSpecs.map((spec) => {
      const mat = new THREE.MeshStandardMaterial({
        color: spec.color,
        emissive: spec.color,
        emissiveIntensity: 0.55,
        metalness: 0.65,
        roughness: 0.2,
      });
      const mesh = new THREE.Mesh(new THREE.TorusGeometry(spec.r, spec.tube, 20, 96), mat);
      mesh.rotation.set(spec.rx, spec.ry, 0);
      root.add(mesh);
      return { mesh, spec };
    });

    // Pulsing central biometric core
    const coreMat = new THREE.MeshStandardMaterial({
      color: new THREE.Color(stRef.current.accent),
      emissive: new THREE.Color(stRef.current.accent),
      emissiveIntensity: 0.9,
      metalness: 0.4,
      roughness: 0.15,
    });
    const core = new THREE.Mesh(new THREE.IcosahedronGeometry(0.36, 1), coreMat);
    root.add(core);

    const halo = new THREE.Mesh(
      new THREE.TorusGeometry(2.05, 0.01, 8, 96),
      new THREE.MeshBasicMaterial({ color: 0xffffff, transparent: true, opacity: 0.14 })
    );
    root.add(halo);

    const animate = () => {
      rafRef.current = requestAnimationFrame(animate);
      const st = stRef.current;
      const t = Date.now() * 0.001;

      coreMat.color.lerp(new THREE.Color(st.accent), 0.12);
      coreMat.emissive.lerp(new THREE.Color(st.accent), 0.12);
      rim.color.lerp(new THREE.Color(st.accent), 0.1);

      if (!st.dragging) {
        st.rotY += st.velY;
        st.rotX += st.velX;
        st.velY *= 0.965;
        st.velX *= 0.95;
        if (Math.abs(st.velY) < 0.003) st.velY = 0.004;
      }

      st.pulse *= 0.9;
      root.rotation.set(st.rotX, st.rotY, 0);
      const beat = 1 + Math.sin(t * 2.8) * 0.045 + st.pulse * 0.18;
      core.scale.setScalar(beat);
      core.rotation.y = t * 0.8;

      rings.forEach(({ mesh, spec }, idx) => {
        mesh.rotation.x = spec.rx + Math.sin(t * (0.45 + idx * 0.12)) * 0.25;
        mesh.rotation.y = spec.ry + t * (idx % 2 === 0 ? 0.35 : -0.28);
        mesh.scale.setScalar(1 + st.pulse * (0.04 * (4 - idx)));
      });

      renderer.render(scene, camera);
      gl.endFrameEXP();
    };
    animate();
  };

  return (
    <View style={[styles.container, { height }]} {...panResponder.panHandlers}>
      <GLView style={styles.gl} onContextCreate={onContextCreate} />
    </View>
  );
}

const styles = StyleSheet.create({
  container: { width: "100%", overflow: "hidden" },
  gl: { flex: 1 },
});
