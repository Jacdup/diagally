import type { Strings } from "../strings";

export default {
  back: "Retour", settings: "Réglages", dismiss: "Fermer", cancel: "Annuler", proceed: "Continuer",
  close: "Fermer", disconnect: "Déconnecter", connectedTo: (name) => "Connecté à " + name,
  screens: { label: "Écrans", ecu: "Calculateurs", diagnostics: "Diagnostic", dashboards: "Tableaux de bord", logs: "Journal" },
  connect: {
    title: "Connecter un adaptateur", hint: "Branchez l’adaptateur et mettez le contact.",
    connection: "Connexion", port: "Port", refresh: "Actualiser", address: "Adresse", car: "Véhicule",
    canRate: "Débit CAN", rates: { auto: "Automatique" }, modes: { demo: "Démo" },
    connect: "Connecter", connecting: "Connexion…", demo: "Véhicule simulé sans adaptateur.",
    noUsb: "Aucun adaptateur USB détecté.", noBluetooth: "Aucun adaptateur Bluetooth associé.",
    lookingForCar: "Recherche du véhicule…", noCar: "Aucun véhicule détecté. Branchez le câble Ethernet et mettez le contact.",
  },
  database: { label: "Base de calculateurs", browse: "Choisir…", opening: "Ouverture…", need: "Choisissez une base pour rechercher les calculateurs." },
  vehicle: { vehicle: "Véhicule", all: "Tous les véhicules (lent)", intro: "Choisissez un véhicule pour lancer la recherche.",
    scan: "Rechercher", rescan: "Relancer", choose: "Choisir un calculateur", save: "Enregistrer", openSaved: "Ouvrir un véhicule" },
  ecu: { live: "Mesures", faults: "Défauts", info: "Informations", command: "Commande" },
  live: { screens: "Écrans", search: "Rechercher un écran ou une valeur", record: "Enregistrer", view: "Vue",
    layout: "Disposition", list: "Liste", noScreens: "Ce calculateur ne propose aucun écran.",
    refresh: "Actualisation", colors: "Couleurs d’origine" },
  logs: { trips: "Trajets", now: "Maintenant", start: "Démarrer l’enregistrement", stop: "Arrêter l’enregistrement",
    date: "Date", distance: "Distance", runtime: "Durée moteur", average: "Vitesse moyenne", export: "Exporter en CSV",
    remove: "Supprimer", none: "Aucun trajet enregistré.", min: "Minimum", max: "Maximum", last: "Dernière valeur" },
  settingsPanel: { units: "Unités", metric: "Métriques", imperial: "Impériales", expert: "Mode expert", turnOn: "Activer" },
} satisfies Strings;
