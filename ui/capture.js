// What the capture is doing, in words the player can act on.

export const isKnown = (text) => Boolean(text) && !text.startsWith("En attente");

// `tone` colours the badge; `title` and `advice` are there while something is left to do.
export function captureStatus(capture, network, username) {
  const { mode, detail, needsElevation } = capture;
  if (mode === "initializing") return { tone: "waiting", label: "Démarrage" };
  if (mode !== "npcap" && mode !== "rawSocket") {
    return {
      tone: "off",
      label: "Capture arrêtée",
      title: "La capture est arrêtée",
      advice: needsElevation
        ? "Installez Npcap (npcap.com), puis relancez Albion Stats. Sans Npcap, la capture ne marche qu'en administrateur."
        : detail,
      elevate: needsElevation,
    };
  }
  if (isKnown(username)) return { tone: "live", label: "Capture active" };
  const waiting = { tone: "waiting", label: "En écoute" };
  if (network.datagramsSeen === 0) {
    const npcap = mode === "npcap" ? "" : " Si rien n'arrive, installez Npcap (npcap.com).";
    return { ...waiting, title: "Aucun paquet d'Albion reçu", advice: `Lancez Albion Online. S'il est déjà ouvert, changez de zone.${npcap}` };
  }
  if (network.telemetryEventsProcessed === 0) {
    return {
      ...waiting,
      title: "Des paquets arrivent, mais aucun n'est compris",
      advice: "Changez de zone. Si ce message reste après une mise à jour du jeu, attendez une nouvelle version d'Albion Stats.",
    };
  }
  return {
    ...waiting,
    title: "Votre personnage n'est pas encore reconnu",
    advice: "Changez de zone ou ramassez du silver. Rien n'est compté avant.",
  };
}
