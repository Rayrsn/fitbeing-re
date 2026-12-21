import React, { useEffect, useRef } from "react";
import { PanResponder, StyleSheet, View } from "react-native";
import { GLView, ExpoWebGLRenderingContext } from "expo-gl";
import * as Haptics from "expo-haptics";
import * as THREE from "three";

interface WatchScene3DProps {
  accentColor: string;
  explodedMode?: boolean;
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

/**
 * Studio-lit anodized dark titanium Btalk 3 GPS hero watch.
 * Drag to inspect from any angle, tap for a subtle haptic pulse, toggle exploded view.
 */
export function WatchScene3D({
  accentColor,
  explodedMode = false,
  pulseTrigger,
  height = 285,
}: WatchScene3DProps) {
  const stRef = useRef({
    rotX: 0.16,
    rotY: -0.28,
    velX: 0,
    velY: 0,
    dragging: false,
    lastX: 0,
    lastY: 0,
    explode: 0,
    targetExplode: 0,
    pulse: 0,
    accent: accentColor,
  });

  const lastPulseRef = useRef(pulseTrigger);
  const rafRef = useRef<number | null>(null);
  const accentMatsRef = useRef<THREE.MeshStandardMaterial[]>([]);

  useEffect(() => {
    stRef.current.targetExplode = explodedMode ? 1 : 0;
  }, [explodedMode]);

  useEffect(() => {
    stRef.current.accent = accentColor;
    const c = new THREE.Color(accentColor);
    for (const mat of accentMatsRef.current) {
      mat.color.copy(c);
      mat.emissive.copy(c);
    }
  }, [accentColor]);

  useEffect(() => {
    if (pulseTrigger !== lastPulseRef.current) {
      lastPulseRef.current = pulseTrigger;
      stRef.current.pulse = 1;
      stRef.current.velY += 0.08;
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
        stRef.current.dragging = true;
        stRef.current.lastX = evt.nativeEvent.pageX;
        stRef.current.lastY = evt.nativeEvent.pageY;
      },
      onPanResponderMove: (evt) => {
        const dx = evt.nativeEvent.pageX - stRef.current.lastX;
        const dy = evt.nativeEvent.pageY - stRef.current.lastY;
        stRef.current.lastX = evt.nativeEvent.pageX;
        stRef.current.lastY = evt.nativeEvent.pageY;
        stRef.current.rotY += dx * 0.011;
        stRef.current.rotX = Math.max(-1.2, Math.min(1.2, stRef.current.rotX + dy * 0.01));
        stRef.current.velY = dx * 0.003;
        stRef.current.velX = dy * 0.0025;
      },
      onPanResponderRelease: (_evt, gesture) => {
        stRef.current.dragging = false;
        if (Math.abs(gesture.dx) < 5 && Math.abs(gesture.dy) < 5) {
          stRef.current.pulse = 1;
          Haptics.impactAsync(Haptics.ImpactFeedbackStyle.Light).catch(() => {});
        }
      },
    })
  ).current;

  const onContextCreate = (gl: ExpoWebGLRenderingContext) => {
    const { renderer, width, height: bufH } = makeRenderer(gl);
    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera(32, width / bufH, 0.1, 100);
    camera.position.set(0, 0.05, 6.2);

    // Clean industrial product photography lighting
    scene.add(new THREE.AmbientLight(0xd8e0f0, 0.65));

    const key = new THREE.DirectionalLight(0xffffff, 2.8);
    key.position.set(3.5, 4.5, 6);
    scene.add(key);

    const softFill = new THREE.DirectionalLight(0x9fb4d8, 1.15);
    softFill.position.set(-4, -1, 3.5);
    scene.add(softFill);

    const topRim = new THREE.PointLight(0xffffff, 4.5, 16);
    topRim.position.set(0, 4.2, -1.8);
    scene.add(topRim);

    const brushedTitanium = new THREE.MeshStandardMaterial({
      color: 0x3b4049,
      metalness: 0.94,
      roughness: 0.24,
    });
    const darkChassis = new THREE.MeshStandardMaterial({
      color: 0x171a20,
      metalness: 0.88,
      roughness: 0.32,
    });
    const strapMat = new THREE.MeshStandardMaterial({
      color: 0x111317,
      metalness: 0.08,
      roughness: 0.86,
    });
    const sapphireMat = new THREE.MeshStandardMaterial({
      color: 0x050608,
      metalness: 0.9,
      roughness: 0.07,
    });
    const redAccent = new THREE.MeshStandardMaterial({
      color: 0xdc2626,
      metalness: 0.65,
      roughness: 0.28,
    });
    const silverHand = new THREE.MeshStandardMaterial({
      color: 0xe8ecf2,
      metalness: 0.85,
      roughness: 0.2,
    });
    const accentColorObj = new THREE.Color(stRef.current.accent);
    const dialAccentMat = new THREE.MeshStandardMaterial({
      color: accentColorObj,
      emissive: accentColorObj,
      emissiveIntensity: 0.65,
      metalness: 0.35,
      roughness: 0.2,
    });
    accentMatsRef.current = [dialAccentMat];

    const watch = new THREE.Group();
    scene.add(watch);

    // Anodized case body
    const caseBody = new THREE.Mesh(
      new THREE.CylinderGeometry(1.16, 1.1, 0.36, 64),
      darkChassis
    );
    caseBody.rotation.x = Math.PI / 2;
    watch.add(caseBody);

    // Rear ceramic + optical sensor cluster
    const backLayer = new THREE.Group();
    const sensorBase = new THREE.Mesh(
      new THREE.CylinderGeometry(0.64, 0.56, 0.1, 36),
      brushedTitanium
    );
    sensorBase.rotation.x = Math.PI / 2;
    sensorBase.position.z = -0.21;
    const sensorWindow = new THREE.Mesh(
      new THREE.CylinderGeometry(0.32, 0.32, 0.04, 28),
      sapphireMat
    );
    sensorWindow.rotation.x = Math.PI / 2;
    sensorWindow.position.z = -0.265;
    backLayer.add(sensorBase, sensorWindow);
    watch.add(backLayer);

    // Brushed chamfered bezel
    const bezelLayer = new THREE.Group();
    const bezelOuter = new THREE.Mesh(
      new THREE.TorusGeometry(1.11, 0.075, 28, 72),
      brushedTitanium
    );
    bezelOuter.position.z = 0.185;
    const bezelInnerLip = new THREE.Mesh(
      new THREE.TorusGeometry(1.03, 0.022, 16, 72),
      darkChassis
    );
    bezelInnerLip.position.z = 0.215;
    bezelLayer.add(bezelOuter, bezelInnerLip);
    watch.add(bezelLayer);

    // Sapphire dial + understated luxury indices + hands
    const dialLayer = new THREE.Group();
    const face = new THREE.Mesh(new THREE.CircleGeometry(1.02, 64), sapphireMat);
    face.position.z = 0.175;
    dialLayer.add(face);

    const dialTrack = new THREE.Mesh(
      new THREE.TorusGeometry(0.92, 0.009, 10, 72),
      dialAccentMat
    );
    dialTrack.position.z = 0.19;
    dialLayer.add(dialTrack);

    for (let i = 0; i < 12; i++) {
      const ang = (i / 12) * Math.PI * 2;
      const major = i % 3 === 0;
      const tick = new THREE.Mesh(
        new THREE.BoxGeometry(major ? 0.042 : 0.02, major ? 0.14 : 0.075, 0.014),
        major ? silverHand : brushedTitanium
      );
      tick.position.set(Math.sin(ang) * 0.82, Math.cos(ang) * 0.82, 0.195);
      tick.rotation.z = -ang;
      dialLayer.add(tick);
    }

    const hourPivot = new THREE.Group();
    hourPivot.position.z = 0.21;
    const hourHand = new THREE.Mesh(new THREE.BoxGeometry(0.052, 0.44, 0.018), silverHand);
    hourHand.position.y = 0.19;
    hourPivot.add(hourHand);

    const minPivot = new THREE.Group();
    minPivot.position.z = 0.225;
    const minHand = new THREE.Mesh(new THREE.BoxGeometry(0.032, 0.68, 0.018), silverHand);
    minHand.position.y = 0.31;
    minPivot.add(minHand);

    const secPivot = new THREE.Group();
    secPivot.position.z = 0.24;
    const secHand = new THREE.Mesh(new THREE.BoxGeometry(0.012, 0.78, 0.012), dialAccentMat);
    secHand.position.y = 0.29;
    secPivot.add(secHand);

    const pin = new THREE.Mesh(new THREE.CylinderGeometry(0.048, 0.048, 0.04, 24), brushedTitanium);
    pin.rotation.x = Math.PI / 2;
    pin.position.z = 0.248;

    dialLayer.add(hourPivot, minPivot, secPivot, pin);
    watch.add(dialLayer);

    // Knurled crown + red-striped lower pusher (matching real Btalk 3 GPS hardware)
    const crownLayer = new THREE.Group();
    const crown = new THREE.Mesh(
      new THREE.CylinderGeometry(0.155, 0.155, 0.13, 28),
      brushedTitanium
    );
    crown.rotation.z = Math.PI / 2;
    crown.position.set(1.22, 0.28, 0);

    const pusher = new THREE.Mesh(
      new THREE.BoxGeometry(0.11, 0.28, 0.11),
      darkChassis
    );
    pusher.position.set(1.17, -0.32, 0);

    const pusherLine = new THREE.Mesh(
      new THREE.BoxGeometry(0.115, 0.045, 0.115),
      redAccent
    );
    pusherLine.position.set(1.17, -0.32, 0);
    crownLayer.add(crown, pusher, pusherLine);
    watch.add(crownLayer);

    // Curved matte lugs + ribbed strap
    const strapLayer = new THREE.Group();
    for (const sign of [1, -1]) {
      const lugL = new THREE.Mesh(new THREE.BoxGeometry(0.14, 0.44, 0.24), brushedTitanium);
      lugL.position.set(-0.56, sign * 1.15, -0.06);
      const lugR = new THREE.Mesh(new THREE.BoxGeometry(0.14, 0.44, 0.24), brushedTitanium);
      lugR.position.set(0.56, sign * 1.15, -0.06);

      const seg1 = new THREE.Mesh(new THREE.BoxGeometry(0.92, 0.56, 0.15), strapMat);
      seg1.position.set(0, sign * 1.38, -0.14);
      seg1.rotation.x = sign * 0.22;

      const seg2 = new THREE.Mesh(new THREE.BoxGeometry(0.88, 0.58, 0.13), strapMat);
      seg2.position.set(0, sign * 1.84, -0.34);
      seg2.rotation.x = sign * 0.48;

      strapLayer.add(lugL, lugR, seg1, seg2);
    }
    watch.add(strapLayer);

    const animate = () => {
      rafRef.current = requestAnimationFrame(animate);
      const st = stRef.current;

      if (!st.dragging) {
        st.rotY += st.velY;
        st.rotX += st.velX;
        st.velY *= 0.92;
        st.velX *= 0.92;
        // Subtle editorial breath sway around hero angle
        const t = Date.now() * 0.00055;
        st.rotY += (Math.sin(t) * 0.24 - 0.12 - st.rotY) * 0.01;
        st.rotX += (0.14 + Math.cos(t * 0.8) * 0.06 - st.rotX) * 0.012;
      }

      st.explode += (st.targetExplode - st.explode) * 0.1;
      bezelLayer.position.z = st.explode * 0.6;
      dialLayer.position.z = st.explode * 0.28;
      backLayer.position.z = -st.explode * 0.52;
      crownLayer.position.x = st.explode * 0.45;
      strapLayer.scale.setScalar(1 + st.explode * 0.07);

      st.pulse *= 0.9;
      watch.scale.setScalar(1 + st.pulse * 0.045);
      watch.rotation.set(st.rotX, st.rotY, 0);

      const now = new Date();
      const s = now.getSeconds() + now.getMilliseconds() / 1000;
      const m = now.getMinutes() + s / 60;
      const h = (now.getHours() % 12) + m / 60;
      secPivot.rotation.z = -(s / 60) * Math.PI * 2;
      minPivot.rotation.z = -(m / 60) * Math.PI * 2;
      hourPivot.rotation.z = -(h / 12) * Math.PI * 2;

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
