import React, { useEffect, useRef } from "react";
import { PanResponder, StyleSheet, View } from "react-native";
import { GLView, ExpoWebGLRenderingContext } from "expo-gl";
import * as Haptics from "expo-haptics";
import * as THREE from "three";

interface WatchScene3DProps {
  accentColor: string;
  wireframeMode: boolean;
  explodedMode: boolean;
  pulseTrigger: number;
  height?: number;
}

function makeRenderer(gl: ExpoWebGLRenderingContext) {
  const width = gl.drawingBufferWidth;
  const height = gl.drawingBufferHeight;
  const canvasShim = {
    width,
    height,
    style: {},
    addEventListener: () => {},
    removeEventListener: () => {},
    clientHeight: height,
    getContext: () => gl,
  };
  const renderer = new THREE.WebGLRenderer({
    canvas: canvasShim as unknown as HTMLCanvasElement,
    context: gl as unknown as WebGLRenderingContext,
    antialias: true,
    alpha: true,
  });
  renderer.setSize(width, height, false);
  renderer.setPixelRatio(1);
  renderer.setClearColor(0x000000, 0);
  return { renderer, width, height };
}

export function WatchScene3D({
  accentColor,
  wireframeMode,
  explodedMode,
  pulseTrigger,
  height = 350,
}: WatchScene3DProps) {
  const stateRef = useRef({
    rotX: 0.34,
    rotY: -0.45,
    velX: 0.002,
    velY: 0.008,
    dragging: false,
    lastX: 0,
    lastY: 0,
    pulse: 0,
    explode: 0,
    targetExplode: 0,
    wireframe: false,
    accent: accentColor,
  });

  const lastPulseRef = useRef(pulseTrigger);
  const rafRef = useRef<number | null>(null);
  const accentMatsRef = useRef<THREE.MeshStandardMaterial[]>([]);
  const allMatsRef = useRef<THREE.Material[]>([]);

  useEffect(() => {
    stateRef.current.targetExplode = explodedMode ? 1 : 0;
  }, [explodedMode]);

  useEffect(() => {
    stateRef.current.wireframe = wireframeMode;
    for (const mat of allMatsRef.current) {
      if ("wireframe" in mat) {
        (mat as THREE.MeshStandardMaterial).wireframe = wireframeMode;
      }
    }
  }, [wireframeMode]);

  useEffect(() => {
    stateRef.current.accent = accentColor;
    const c = new THREE.Color(accentColor);
    for (const mat of accentMatsRef.current) {
      mat.color.copy(c);
      mat.emissive.copy(c);
    }
  }, [accentColor]);

  useEffect(() => {
    if (pulseTrigger !== lastPulseRef.current) {
      lastPulseRef.current = pulseTrigger;
      stateRef.current.pulse = 1.0;
      stateRef.current.velY += 0.14;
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
      onPanResponderGrant: (evt) => {
        stateRef.current.dragging = true;
        stateRef.current.lastX = evt.nativeEvent.pageX;
        stateRef.current.lastY = evt.nativeEvent.pageY;
      },
      onPanResponderMove: (evt) => {
        const dx = evt.nativeEvent.pageX - stateRef.current.lastX;
        const dy = evt.nativeEvent.pageY - stateRef.current.lastY;
        stateRef.current.lastX = evt.nativeEvent.pageX;
        stateRef.current.lastY = evt.nativeEvent.pageY;
        stateRef.current.rotY += dx * 0.012;
        stateRef.current.rotX = Math.max(-1.3, Math.min(1.3, stateRef.current.rotX + dy * 0.01));
        stateRef.current.velY = dx * 0.004;
        stateRef.current.velX = dy * 0.003;
      },
      onPanResponderRelease: (_evt, gesture) => {
        stateRef.current.dragging = false;
        if (Math.abs(gesture.dx) < 5 && Math.abs(gesture.dy) < 5) {
          stateRef.current.pulse = 1.0;
          stateRef.current.velY += 0.11;
          Haptics.impactAsync(Haptics.ImpactFeedbackStyle.Medium).catch(() => {});
        }
      },
    })
  ).current;

  const onContextCreate = (gl: ExpoWebGLRenderingContext) => {
    const { renderer, width, height: bufH } = makeRenderer(gl);
    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera(36, width / bufH, 0.1, 100);
    camera.position.set(0, 0.15, 6.2);

    // Studio three-point + rim lighting
    const ambient = new THREE.AmbientLight(0x8899bb, 0.9);
    scene.add(ambient);

    const keyLight = new THREE.DirectionalLight(0xffffff, 2.2);
    keyLight.position.set(4, 5, 6);
    scene.add(keyLight);

    const rimLight = new THREE.PointLight(new THREE.Color(stateRef.current.accent), 5.0, 18);
    rimLight.position.set(-3.5, 2.2, 3.0);
    scene.add(rimLight);

    const backLight = new THREE.PointLight(0x6c63ff, 3.5, 16);
    backLight.position.set(3.2, -2.5, -2.5);
    scene.add(backLight);

    const accentMats: THREE.MeshStandardMaterial[] = [];
    const allMats: THREE.Material[] = [];

    const titaniumMat = new THREE.MeshStandardMaterial({
      color: 0x262a33,
      metalness: 0.92,
      roughness: 0.22,
    });
    const darkMetalMat = new THREE.MeshStandardMaterial({
      color: 0x11141a,
      metalness: 0.85,
      roughness: 0.35,
    });
    const strapMat = new THREE.MeshStandardMaterial({
      color: 0x0e1015,
      metalness: 0.1,
      roughness: 0.82,
    });
    const glassMat = new THREE.MeshStandardMaterial({
      color: 0x05070c,
      metalness: 0.95,
      roughness: 0.08,
      transparent: true,
      opacity: 0.88,
    });
    const accentColorObj = new THREE.Color(stateRef.current.accent);
    const accentMat = new THREE.MeshStandardMaterial({
      color: accentColorObj,
      emissive: accentColorObj,
      emissiveIntensity: 0.9,
      metalness: 0.4,
      roughness: 0.2,
    });
    const tickMat = new THREE.MeshStandardMaterial({
      color: 0xf4f6fa,
      emissive: 0xffffff,
      emissiveIntensity: 0.35,
      metalness: 0.3,
      roughness: 0.3,
    });
    accentMats.push(accentMat);
    allMats.push(titaniumMat, darkMetalMat, strapMat, glassMat, accentMat, tickMat);

    const watchGroup = new THREE.Group();
    scene.add(watchGroup);

    // Core titanium case
    const caseMesh = new THREE.Mesh(
      new THREE.CylinderGeometry(1.18, 1.12, 0.38, 64),
      titaniumMat
    );
    caseMesh.rotation.x = Math.PI / 2;
    watchGroup.add(caseMesh);

    // Rear sensor dome
    const backLayer = new THREE.Group();
    const sensorRing = new THREE.Mesh(
      new THREE.CylinderGeometry(0.62, 0.56, 0.12, 32),
      darkMetalMat
    );
    sensorRing.rotation.x = Math.PI / 2;
    sensorRing.position.z = -0.22;
    const sensorLed = new THREE.Mesh(
      new THREE.CylinderGeometry(0.16, 0.16, 0.04, 16),
      accentMat
    );
    sensorLed.rotation.x = Math.PI / 2;
    sensorLed.position.z = -0.29;
    backLayer.add(sensorRing, sensorLed);
    watchGroup.add(backLayer);

    // Chamfered bezel
    const bezelLayer = new THREE.Group();
    const bezel = new THREE.Mesh(new THREE.TorusGeometry(1.14, 0.085, 24, 64), titaniumMat);
    bezel.position.z = 0.19;
    const accentRing = new THREE.Mesh(new THREE.TorusGeometry(1.0, 0.018, 16, 64), accentMat);
    accentRing.position.z = 0.21;
    bezelLayer.add(bezel, accentRing);
    watchGroup.add(bezelLayer);

    // Dial / obsidian display + ticks + live hands
    const dialLayer = new THREE.Group();
    const face = new THREE.Mesh(new THREE.CircleGeometry(1.04, 64), glassMat);
    face.position.z = 0.18;
    dialLayer.add(face);

    const innerRing = new THREE.Mesh(new THREE.TorusGeometry(0.76, 0.008, 12, 64), tickMat);
    innerRing.position.z = 0.195;
    dialLayer.add(innerRing);

    for (let i = 0; i < 12; i++) {
      const ang = (i / 12) * Math.PI * 2;
      const isMajor = i % 3 === 0;
      const tick = new THREE.Mesh(
        new THREE.BoxGeometry(isMajor ? 0.055 : 0.025, isMajor ? 0.18 : 0.1, 0.02),
        isMajor ? accentMat : tickMat
      );
      tick.position.set(Math.sin(ang) * 0.88, Math.cos(ang) * 0.88, 0.2);
      tick.rotation.z = -ang;
      dialLayer.add(tick);
    }

    const hourPivot = new THREE.Group();
    hourPivot.position.z = 0.22;
    const hourHand = new THREE.Mesh(new THREE.BoxGeometry(0.055, 0.46, 0.02), tickMat);
    hourHand.position.y = 0.21;
    hourPivot.add(hourHand);

    const minPivot = new THREE.Group();
    minPivot.position.z = 0.235;
    const minHand = new THREE.Mesh(new THREE.BoxGeometry(0.036, 0.72, 0.02), tickMat);
    minHand.position.y = 0.34;
    minPivot.add(minHand);

    const secPivot = new THREE.Group();
    secPivot.position.z = 0.25;
    const secHand = new THREE.Mesh(new THREE.BoxGeometry(0.014, 0.84, 0.016), accentMat);
    secHand.position.y = 0.32;
    secPivot.add(secHand);

    const centerPin = new THREE.Mesh(new THREE.CylinderGeometry(0.055, 0.055, 0.05, 24), accentMat);
    centerPin.rotation.x = Math.PI / 2;
    centerPin.position.z = 0.255;

    dialLayer.add(hourPivot, minPivot, secPivot, centerPin);
    watchGroup.add(dialLayer);

    // Crown & side pusher
    const crownLayer = new THREE.Group();
    const crown = new THREE.Mesh(new THREE.CylinderGeometry(0.16, 0.16, 0.14, 24), titaniumMat);
    crown.rotation.z = Math.PI / 2;
    crown.position.set(1.24, 0.26, 0);
    const crownCap = new THREE.Mesh(new THREE.CylinderGeometry(0.1, 0.1, 0.15, 24), accentMat);
    crownCap.rotation.z = Math.PI / 2;
    crownCap.position.set(1.25, 0.26, 0);
    const pusher = new THREE.Mesh(new THREE.BoxGeometry(0.12, 0.26, 0.12), darkMetalMat);
    pusher.position.set(1.2, -0.34, 0);
    crownLayer.add(crown, crownCap, pusher);
    watchGroup.add(crownLayer);

    // Sculpted lugs + strap segments
    const strapLayer = new THREE.Group();
    for (const sign of [1, -1]) {
      const seg1 = new THREE.Mesh(new THREE.BoxGeometry(0.96, 0.56, 0.16), strapMat);
      seg1.position.set(0, sign * 1.38, -0.14);
      seg1.rotation.x = sign * 0.22;
      const seg2 = new THREE.Mesh(new THREE.BoxGeometry(0.92, 0.58, 0.14), strapMat);
      seg2.position.set(0, sign * 1.84, -0.34);
      seg2.rotation.x = sign * 0.48;
      strapLayer.add(seg1, seg2);
    }
    watchGroup.add(strapLayer);

    // Orbital telemetry satellites (fun, interactive!)
    const orbitGroup = new THREE.Group();
    const gpsSat = new THREE.Mesh(new THREE.IcosahedronGeometry(0.14, 0), accentMat);
    gpsSat.position.set(2.0, 0.65, 0.25);
    const hrSat = new THREE.Mesh(new THREE.TorusGeometry(0.12, 0.035, 12, 24), tickMat);
    hrSat.position.set(-1.9, -0.75, 0.35);
    const orbitRing = new THREE.Mesh(
      new THREE.TorusGeometry(1.95, 0.008, 12, 96),
      new THREE.MeshBasicMaterial({ color: 0xffffff, transparent: true, opacity: 0.14 })
    );
    orbitRing.rotation.x = Math.PI * 0.38;
    orbitRing.rotation.y = Math.PI * 0.14;
    orbitGroup.add(gpsSat, hrSat, orbitRing);
    scene.add(orbitGroup);

    // Shockwave ring on tap / pulse
    const pulseMat = new THREE.MeshBasicMaterial({
      color: accentColorObj,
      transparent: true,
      opacity: 0,
      side: THREE.DoubleSide,
    });
    const pulseRing = new THREE.Mesh(new THREE.RingGeometry(1.05, 1.16, 64), pulseMat);
    pulseRing.position.z = 0.28;
    watchGroup.add(pulseRing);

    // Floating dust particles
    const starCount = 90;
    const starPositions = new Float32Array(starCount * 3);
    for (let i = 0; i < starCount; i++) {
      starPositions[i * 3] = (Math.random() - 0.5) * 9;
      starPositions[i * 3 + 1] = (Math.random() - 0.5) * 7;
      starPositions[i * 3 + 2] = (Math.random() - 0.5) * 5 - 1.5;
    }
    const starGeo = new THREE.BufferGeometry();
    starGeo.setAttribute("position", new THREE.BufferAttribute(starPositions, 3));
    const stars = new THREE.Points(
      starGeo,
      new THREE.PointsMaterial({ color: 0xffffff, size: 0.04, transparent: true, opacity: 0.55 })
    );
    scene.add(stars);

    accentMatsRef.current = accentMats;
    allMatsRef.current = allMats;

    const animate = () => {
      rafRef.current = requestAnimationFrame(animate);
      const st = stateRef.current;

      // Sync rim & pulse light colors
      const targetColor = new THREE.Color(st.accent);
      rimLight.color.lerp(targetColor, 0.1);
      pulseMat.color.lerp(targetColor, 0.15);

      if (!st.dragging) {
        st.rotY += st.velY;
        st.rotX += st.velX;
        st.velY *= 0.96;
        st.velX *= 0.94;
        if (Math.abs(st.velY) < 0.0025) st.velY = 0.0032;
        st.rotX += (0.28 - st.rotX) * 0.015;
      }

      const t = Date.now() * 0.001;
      watchGroup.rotation.set(st.rotX, st.rotY, 0);
      watchGroup.position.y = Math.sin(t * 1.4) * 0.09;

      // Smooth exploded-view animation
      st.explode += (st.targetExplode - st.explode) * 0.1;
      bezelLayer.position.z = st.explode * 0.65;
      dialLayer.position.z = st.explode * 0.32;
      backLayer.position.z = -st.explode * 0.55;
      crownLayer.position.x = st.explode * 0.5;
      strapLayer.scale.setScalar(1 + st.explode * 0.08);

      // Shockwave pulse
      if (st.pulse > 0.01) {
        st.pulse *= 0.92;
        const sc = 1 + (1 - st.pulse) * 1.65;
        pulseRing.scale.setScalar(sc);
        pulseMat.opacity = st.pulse * 0.85;
      } else {
        pulseMat.opacity = 0;
      }

      // Live clock hands
      const now = new Date();
      const s = now.getSeconds() + now.getMilliseconds() / 1000;
      const m = now.getMinutes() + s / 60;
      const h = (now.getHours() % 12) + m / 60;
      secPivot.rotation.z = -(s / 60) * Math.PI * 2;
      minPivot.rotation.z = -(m / 60) * Math.PI * 2;
      hourPivot.rotation.z = -(h / 12) * Math.PI * 2;

      // Orbit satellites
      orbitGroup.rotation.y = t * 0.35;
      orbitGroup.rotation.z = Math.sin(t * 0.4) * 0.18;
      gpsSat.rotation.x += 0.03;
      gpsSat.rotation.y += 0.02;
      hrSat.rotation.y -= 0.04;
      stars.rotation.y = t * 0.03;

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
  container: {
    width: "100%",
    overflow: "hidden",
  },
  gl: {
    flex: 1,
  },
});
