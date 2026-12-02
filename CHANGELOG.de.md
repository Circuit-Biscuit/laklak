# Änderungsprotokoll

<!-- Jeder Eintrag beginnt mit einer fetten Einleitung, die für sich allein verständlich ist (Einstellungen › Neuigkeiten
     in der App listet nur sie auf). Text für Serverbetreiber steht unter "### Für alle, die Laklak betreiben oder
     bauen"; die App blendet Abschnitte aus, deren Überschrift mit "Für alle, die Laklak" beginnt. Versionsüberschriften
     und Abschnittsreihenfolge bleiben wie in CHANGELOG.md. Beim Release `## Unreleased` in allen drei Dateien
     umbenennen. -->

## Unreleased

### Geändert

- **Flüssigere Bildschirmübertragungen.** Streams, die du ansiehst, laufen jetzt 150 ms versetzt. Ein kurzes Stocken
  beim Teilenden oder im Netz wird so geglättet, statt das Bild einfrieren zu lassen. Sprache und Kameras bleiben so
  schnell wie bisher.

## [0.16.1] — 2026-12-02

### Geändert

- **Dein ganzes Profil wird an einer Stelle bearbeitet.** Profil bearbeiten auf deiner Profilseite enthält jetzt auch
  dein Bild, deinen Anzeigenamen, Status und deine Fotos (unter Über dich), und ein neuer Tab In einem Space für
  Spitzname, Bild, Status und Über mich in einem Space. Einstellungen › Profil zeigt deine Karte mit Profil
  bearbeiten und Profil öffnen, und Space-Profil bearbeiten im Menü eines Space öffnet den Tab In einem Space. Jeder
  Knopf Profil bearbeiten öffnet denselben Editor.
- **Profilkarten zeigen deinen Look.** Die Karte, die ein Klick auf einen Namen öffnet, nutzt deinen
  Profilhintergrund als Banner und deinen Avatar-Rahmen statt einer einfarbigen Fläche.
- **Spitznamen auf Karten und Profilen.** In einem Space, in dem jemand einen Spitznamen hat, zeigen Karte und
  Profilseite zuerst diesen, mit dem eigenen Namen neben dem Benutzernamen.

## [0.16.0] — 2026-12-01

### Neu

- **Echo-Unterdrückung und automatische Verstärkungsregelung lassen sich ausschalten.** Unter Einstellungen › Sprachchat
  & Video gibt es je einen Schalter. Sind beide und die Rauschunterdrückung aus, wird dein Mikrofon in Musikqualität
  gesendet, um Freunden live Musik vorzuspielen.
- **Mitgliederliste in der Größe ändern.** Ziehe ihren linken Rand, wie den rechten Rand der Kanalliste; Doppelklick
  setzt sie zurück.
- **Nur Video in Anrufen.** Ein Schalter oben im Anruf blendet alle ohne Kamera oder Stream aus; sie wandern in eine
  Leiste, die weiter zeigt, wer spricht. Wird auf diesem Gerät gemerkt.
- **In den Sprachkanal einladen und Chat öffnen.** Zwei kleine Knöpfe neben dem Zahnrad: einer öffnet das
  Einladungsfenster für diesen Kanal (der Link bringt neue Leute direkt hinein), der andere den Chat des Kanals.
- **Profile.** „Profil öffnen“ auf der Karte zeigt das Profil im Hauptbereich; die Mitgliederliste bleibt. Oben
  der eigene Hintergrund, ein Avatar mit Rahmen, Sprachen, Zeitzone mit den üblichen Online-Zeiten, Land und
  Pronomen, dann Über und Interessen, was ihr gemeinsam habt (Spaces und Spiele), die Spiele und die Vitrine:
  Abzeichen, Daily Word, Fotos und ein Textblock, in der gewählten Reihenfolge. Auf dem Handy eine Spalte.
- **Profil mit Live-Vorschau bearbeiten.** Wähle Hintergrund, Akzentfarbe, Avatar-Rahmen und hervorgehobenes
  Abzeichen, schalte Blöcke aus und sortiere sie per Ziehen, trag Angaben und Interessen ein und sieh vor dem
  Speichern, wie andere es sehen.
- **Lieblingsspiele.** Durchsuche den Steam-Shop und wähle bis zu sechs, mit Cover; Spiele, die nicht auf Steam
  sind, fügst du per Name mit Farbe oder eigenem Cover hinzu. Trag Rang, Hauptrolle und Stunden ein und schalte
  „Sucht Gruppe“ an: Es endet, wenn du einem Anruf beitrittst, oder nach drei Stunden.
- **Abzeichen.** Laklak vergibt sie für Serien und Siege bei Daily Word, Stunden in Anrufen, Streams und das
  Jahr, in dem du dazugekommen bist, zeigt, wie selten jedes ist und wie weit du vom nächsten entfernt bist;
  manche schalten Avatar-Rahmen frei. Blende beliebige davon in deinem Profil aus.
- **Space-Abzeichen.** Wer einen Space verwalten darf, erstellt Abzeichen mit Name, Bild und Farbe und vergibt
  sie an Mitglieder, aus einem Profil oder unter Space-Einstellungen › Abzeichen, und kann sie zurücknehmen.
- **Wer spielt …?** Wähle oben in der Mitgliederliste ein Spiel: Zuerst kommen alle, die eine Gruppe suchen,
  dann alle, die es spielen, nach Rang. Ihre Profilkarte beginnt mit diesem Spiel.

### Geändert

- **Daily Word: drei Wörter am Tag und Hinweise.** Jede Sprache hat jetzt drei Wörter am Tag, eins nach dem anderen;
  deine Tagespunkte (und das Ergebnis in deinem Space) gibt es, sobald alle drei geschafft sind. Du hängst fest? Lass
  dir einen Buchstaben zeigen oder hol dir einen Hinweis, eine kurze Beschreibung des Worts, für je einen Punkt.
- **Anrufe füllen den Bildschirm.** Die Kacheln teilen sich die ganze Anruffläche als Raster statt einer Reihe:
  Streams und Kameras belegen vier Zellen, alle anderen eine. Sprechen verschiebt niemanden; ein mintgrüner Ring
  zeigt es.
- **Neue Stream-Steuerung.** Bewege die Maus über einen Stream: Abkoppeln oben rechts; Lautstärke, Qualität und Vollbild
  unten, und das Qualitätsmenü zeigt, was du empfängst. Nicht mehr ansehen wandert in die Anrufleiste, und die
  Personenleiste unter einem Stream klappt mit ihrem Griff weg. Zieh an ihrer Oberkante, um sie so hoch zu machen,
  wie du willst.
- **Die Sprachkarte sagt, wo du bist.** „Space / Kanal · Zeit" bekommt eine eigene Zeile, und das Verbindungssignal ist
  ein echter Knopf neben dem Zahnrad, eingefärbt nach der Güte deiner Verbindung.

### Behoben

- **Ton beim Bildschirmteilen funktioniert unter Windows.** Die Desktop-App nimmt den Ton jetzt selbst auf: Teilst du
  ein Fenster, hören die Zuschauer nur dieses Programm; teilst du den ganzen Bildschirm, hören sie deinen Computer ohne
  den Anruf, niemand hört sich selbst zurück. Braucht Windows 10 (Version 2004) oder neuer.
- **Das Spiel-Overlay erscheint auf dem Monitor des Spiels.** Bisher öffnete es sich auf dem Monitor, auf dem Laklak
  war.
- **Flüssigeres Bildschirmteilen beim Spielen.** Wo die Grafikkarte H.264 kodieren kann, nutzt das Bildschirmteilen
  jetzt sie statt des Prozessors; Teilen in 1440p bremst dein Spiel und den Stream nicht mehr aus.
- **Der Schließen-Knopf des Fotobetrachters ist in der Desktop-App erreichbar.** Er lag unter der Titelleiste.
- **Der Sprechrahmen um kleine Anruf-Kacheln ist vollständig sichtbar.** Oben und unten war er abgeschnitten.
- **Keine zusätzliche Leiste „teilt Ihren Bildschirm" mehr in der Windows-App.** Beende das Teilen über die Anrufleiste.
- **Daily Word: Buchstaben drehen sich an ihrem Platz.** Die Aufdeck-Animation wirft die Zeile nicht mehr aus dem
  Fenster.
- **Die Mitgliederliste erscheint auf dem Handy.** Der Mitglieder-Knopf im Kanal tat dort nichts.

### Für alle, die Laklak betreiben oder bauen

- **Profile brauchen das Server-Update.** Migration 0020 fügt die Tabellen für Profile, Spiele, Abzeichen und
  Aktivität hinzu (Zeit in Anrufen, Streams, die Online-Stunden, vier Wochen lang); vorhandene Daten bleiben
  unverändert. Neue Routen: `GET /api/users/{id}/profile`, `PUT /api/me/profile`, `/api/spaces/{id}/badges`,
  `/api/spaces/{id}/games`, `/api/spaces/{id}/players`.
- **Der Server fragt die Steam-Shopsuche.** `GET /api/games/search` holt Spielnamen von
  `store.steampowered.com` (zehn Minuten zwischengespeichert, höchstens 60 Anfragen pro Minute); die Apps laden
  Cover direkt vom CDN von Steam.

## [0.15.5] — 2026-11-30

### Geändert

- **Das umgekehrte Logo ist ein App-Symbol.** Wähle es bei den anderen App-Symbolen unter Einstellungen › Darstellung;
  im Infobereich erscheint wieder dein App-Symbol. Die eigene Einstellung Symbol im Infobereich entfällt.

## [0.15.4] — 2026-11-30

### Behoben

- **Sicherheitsupdate für Anrufe.** Die Anrufverschlüsselung des Servers nutzt eine Mathematik-Bibliothek, die auf
  manchen Prozessoren einen Fehler hatte (RUSTSEC-2026-0620). Auf die behobene Version aktualisiert. Server-Update.

## [0.15.3] — 2026-11-30

### Geändert

- **Wähle dein Symbol im Infobereich.** Einstellungen › Darstellung › Symbol im Infobereich: das umgekehrte Logo aus
  0.15.2 (weiterhin Standard) oder wie bisher dasselbe wie das App-Symbol. Nur Desktop-App; macOS behält das App-Symbol.

### Behoben

- **Flüssigere Bildschirmübertragungen für Zuschauer.** Seit 0.13 schätzte der Server falsch ein, wie viel Video er
  jedem Zuschauer schicken kann; Übertragungen erreichten die volle Qualität langsam und ruckelten. Er misst wieder richtig. Server-Update.

## [0.15.2] — 2026-11-29

### Geändert

- **Ein helleres Symbol im Infobereich.** Mit dem App-Symbol Klassisch ist das Symbol neben der Uhr jetzt das Logo umgekehrt:
  eine Kachel von Lila nach Türkis mit dunklem L, die zwischen den grauen Symbolen auffällt. Das App-Symbol selbst und macOS bleiben, wie sie sind.

### Behoben

- **Kein Soundboard-Knopf auf älteren Servern.** Auf einem Server mit 0.14 sahen Eigentümer und Admins einen
  Soundboard-Knopf, der nichts abspielen konnte, und einen Tab Sounds, dessen Uploads mit Fehler 405 scheiterten. Beides
  erscheint jetzt, sobald der Server 0.15 oder neuer läuft.
- **Teilen mit Ton scheitert nicht mehr stumm.** Wenn Windows den Ton deines Computers nicht aufnehmen lässt, startete
  das Teilen gar nicht, ohne Meldung, bis Ton teilen ausgeschaltet war. Laklak sagt das jetzt und bietet gleich
  „Ohne Ton teilen“ an.

## [0.15.1] — 2026-11-29

### Behoben

- **Die Sprachchat-Karte zeigt deinen Anruf wieder.** In 0.15.0 blieb die Zeile unter deinem Namen während eines
  Anrufs manchmal auf „Online“, ohne das Signal-Symbol für deine Verbindung. Kanal, Anrufdauer und Symbol sind wieder da.

## [0.15.0] — 2026-11-29

### Neu

- **Soundboard in deiner Sprachchat-Karte.** Der neue Button zwischen Bildschirmfreigabe und Auflegen öffnet die
  Sounds deines Space: Klick einen an und alle in deinem Anruf hören ihn, jeder mit seiner eigenen
  Soundboard-Lautstärke; das Ohr spielt ihn vorher nur für dich ab. Rechtsklick auf einen Sound macht ihn zum
  Favoriten. Ein Sound nach dem anderen, danach 3 Sekunden Pause. Wer einen Sound abspielt, zeigt dessen Namen auf
  seiner Kachel und in der Kanalliste. Unter Einstellungen › Sprachchat & Video findest du „Soundboard-Sounds hören“
  und die Soundboard-Lautstärke; wenn du jemanden für dich stummschaltest, verstummen auch seine Sounds.
- **Sounds in den Space-Einstellungen.** Wer die neue Berechtigung Sounds verwalten hat, lädt MP3-, OGG- oder
  WAV-Clips hoch (bis 5 Sekunden und 1 MB, 24 pro Space), benennt sie um, stellt die Lautstärke jedes Sounds für alle
  ein und löscht sie. Jeder Space startet mit sechs Laklak-Startsounds. Soundboard benutzen (für alle an) lässt sich
  unter Rollen › Sprachchat pro Rolle oder Kanal ausschalten.
- **Fotos in deinem Profil.** Füge in Einstellungen › Profil unter Über mich bis zu fünf Fotos hinzu und zieh sie in die
  richtige Reihenfolge. Sie erscheinen als Reihe in deiner Profilkarte, in jedem Space gleich; ein Klick zeigt ein Foto
  ganz, mit Pfeilen (oder ← →) zu den anderen, Foto speichern und Foto kopieren. Leute, die du blockiert hast, sehen sie
  nicht.
- **Ein Profilfoto melden.** In der Fotoansicht schickt ⋯ › Foto melden… es an die Admins des Servers. In
  Einstellungen › Meldungen sehen sie das Foto und können genau dieses entfernen, ohne den Rest des Profils anzufassen.
- **Sieh, wer spricht, ohne dein Spiel zu verlassen.** Die Desktop-App kann deinen Anruf sowie DMs und @Erwähnungen
  über einem Spiel anzeigen; schalte es unter Einstellungen › Overlay ein. Klicks gehen ans Spiel durch. Mit
  Shift + F1 entsperrst du es: stummschalten, taub schalten oder den Anruf verlassen, die Boxen verschieben
  oder zu einer Nachricht springen. Es funktioniert, wenn das Spiel randlos oder im Fenster läuft (Windows, macOS,
  Linux unter X11).

### Behoben

- **Hochgeladene GIFs bleiben auch stehen.** Ist GIFs automatisch abspielen aus, warten hochgeladene GIFs im Chat jetzt
  wie GIFs aus Links und der GIF-Auswahl, bis man darauf zeigt.

### Für alle, die Laklak betreiben oder bauen

- **Soundboard-Speicher.** Migration 0017 legt die Tabelle `sounds` an, gibt jedem bestehenden Space die sechs
  Laklak-Startsounds und schaltet die neue Berechtigung Soundboard benutzen für @everyone ein. Die Startclips sind in
  den Server eingebaut; hochgeladene Sounds sind normale Dateien im Datenordner und verschwinden mit der üblichen
  Aufräumung, wenn ein Sound gelöscht wird.
- **Datenbankmigration 0018** fügt `profile_photos` und `reports.photo` hinzu. `GET /api/users/{id}/photos` listet die
  Profilfotos einer Person (für alle, die mit ihr einen Space oder eine DM teilen; leer für Leute, die sie blockiert
  hat), `PATCH /api/me` nimmt `photos` (Upload-IDs in Reihenfolge, höchstens 5, JPG/PNG/WebP/GIF bis 8 MB), und
  `ServerInfo.photos` sagt den Apps, dass der Server Fotos kann. Entfernte Fotos gehen wie ersetzte Avatare an die
  Upload-Bereinigung.
- **Fotomeldungen:** `POST /api/users/{id}/photos/{photo}/report` (Body wie bei einer Nachrichtenmeldung) legt eine
  Meldung mit `photo: true` und der Upload-ID des Fotos als `message_id` an; `Report.photo_url` ist gesetzt, solange das
  Foto noch im Profil ist. Mit `delete` erledigt, wird genau dieses Foto entfernt (Erledigung `photo_removed`).
  Admin-Apps vor 0.15 zeigen sie als leere Nachrichtenmeldung, deren Löschen das Foto entfernt.

## [0.14.0] — 2026-11-29

### Neu

- **Laklak spricht jetzt Türkisch und Deutsch.** Einstellungen › Sprache (oder der Globus auf der Anmeldeseite)
  schaltet die ganze App zwischen English, Türkçe und Deutsch um; Deutsch ist noch Beta. Auch die Neuigkeiten sind
  übersetzt, ältere Versionen bleiben Englisch.
- **Neuigkeiten nach einem Update.** Wenn Laklak sich aktualisiert, zeigt ein Fenster, was sich seit der Version
  geändert hat, die du zuletzt benutzt hast. Mit "Nach Updates nicht anzeigen" hört es auf. Einstellungen ›
  Neuigkeiten schaltet es wieder ein und listet jede Version, eine Zeile pro Änderung: Klick auf eine Zeile für die
  Details, oder auf die Versionsnummer ganz unten in den Einstellungen, um dorthin zu kommen.
- **Kanal duplizieren.** Rechtsklick auf einen Kanal › Kanal duplizieren macht eine leere Kopie mit gleichem Namen,
  Thema, gleicher Kategorie und gleichen Berechtigungen (auch schreibgeschützt, wenn das Original es ist).
- **Hör, wenn jemand live geht.** In deinem Anruf spielt ein kurzer steigender Ton, wenn jemand seinen Bildschirm
  teilt, und ein fallender, wenn er aufhört. Einstellungen › Benachrichtigungen › Sounds schaltet sie mit den anderen
  aus.
- **Sieh, wenn es die Verbindung ist:** Das Signalsymbol in deiner Sprachchat-Karte zeigt deine Verbindung in Grün, Gelb
  oder Rot; ein Klick zeigt Ping, Paketverlust, Jitter, was du sendest und empfängst, und einen Button, der die Details
  für Fehlerberichte kopiert. Andere sehen ein Abzeichen auf deiner Kachel nur, wenn deine Leitung schlecht ist.
- **Schau Bildschirmübertragungen, wenn du willst.** Eine Übertragung in deinem Anruf erscheint als Karte, bis du auf
  Stream ansehen klickst, und vorher lädt nichts herunter; Nicht mehr ansehen sitzt oben rechts. Wenn jemand zu streamen
  beginnt, hörst du einen kurzen Ton und bekommst eine Karte mit Ansehen. Beides sind Schalter unter Einstellungen ›
  Sprachchat & Video: "Bildschirmübertragungen automatisch öffnen" (standardmäßig aus) und "Sag mir, wenn jemand zu
  streamen beginnt".
- **Wechsle Geräte dort, wo du bist:** Rechtsklick (am Handy langes Drücken) auf Mikro-, Headset- oder Kamera-Button
  in der Sprachchat-Karte zeigt die Geräte, einen Live-Mikropegel, Rauschunterdrückung, deine Gesamtlautstärke und die
  Kameraqualität. Ein einfacher Klick schaltet weiter stumm, taub oder die Kamera ein.
- **Hör, wenn jemand deinen Stream anzusehen beginnt:** ein kurzer Zweiklang, während du teilst.
- **Stream auslösen:** Während du jemandes Bildschirm ansiehst, verschiebt Auslösen ihn in ein kleines Fenster, das
  über deinem Spiel bleibt, und eine Karte in Laklak holt ihn zurück. Auf Android übernimmt das kleine Systemfenster,
  wenn du die App beim Ansehen verlässt.
- **Voreinstellungen für Bildschirmübertragung:** Klick auf den leuchtenden Bildschirm-Button während du teilst zeigt
  Text & Details, Flüssiges Gaming, Wenig Bandbreite und deine eigenen gespeicherten Voreinstellungen, den
  Schalter Ton teilen und alle Einstellungen. Gespeicherte Voreinstellungen folgen dir auf deine anderen Geräte.
- **Lautstärke pro Person:** Rechtsklick auf jemanden in deinem Anruf (in der Kanalliste oder auf seiner Kachel) zeigt
  seine Lautstärke, 0–200 %, eine eigene Lautstärke für seinen Stream und Nur für mich stummschalten. Sie wird in
  deinem Konto gespeichert und folgt dir auf jedes Gerät.
- **Moderatoren können jemanden für alle stummschalten oder aus einem Anruf trennen** (neue Berechtigungen Mitglieder
  stummschalten und Mitglieder verschieben); die Stummschaltung bleibt, bis ein Moderator sie aufhebt.
- **Link zu einer Nachricht kopieren.** Rechtsklick auf eine Nachricht › Nachrichtenlink kopieren. Ein Klick auf den
  Link im Chat oder sein Öffnen im Browser führt direkt zur Nachricht.
- **Favoriten.** Rechtsklick auf einen Kanal › Zu Favoriten hinzufügen setzt ihn an den Anfang seines Space.
  Einstellungen › Benachrichtigungen › Nur Favoriten benachrichtigen hält die anderen Kanäle ruhig: Sie zeigen weiter,
  was ungelesen ist, und Direktnachrichten und @Erwähnungen kommen immer durch. In deinem Konto gespeichert, also
  sind Handy und PC gleich.
- **Linkvorschau entfernen.** Rechtsklick auf deine eigene Nachricht › Linkvorschau entfernen blendet ihre Vorschauen
  für immer aus, auch nachdem du sie bearbeitest.
- **Ankündigungs- und Regelkanäle.** Beim Erstellen eines Kanals gibt es jetzt Text, Sprachkanal, Ankündigung und
  Regeln. In einem Ankündigungskanal dürfen nur die Rollen schreiben, die du wählst (Berechtigungen öffnet sich
  gleich danach); alle anderen lesen und reagieren. Ein Regelkanal ist schreibgeschützt, neue Mitglieder landen
  zuerst dort, und "Gelesen" führt sie weiter zum Chat. Beide stehen oben in ihrer Kategorie, mit echtem Megafon und
  Buch als Symbol. Schreibgeschützte Kanäle, die du schon hast, sind jetzt Ankündigungskanäle und funktionieren wie
  vorher.
- **Bot-Falle.** Kanal bearbeiten › Bot-Falle macht einen Kanal zur Falle für Spam-Bots: Wer dort schreibt, wird sofort
  gebannt, und seine Nachrichten der letzten Stunde werden gelöscht. Personen mit Nachrichten verwalten werden nie
  erwischt. Der Kanal bekommt ein Warnzeichen, ein Banner und eine Warnung im Nachrichtenfeld, und die App fragt vor
  dem Schreiben nach. Treffer erscheinen in Space-Einstellungen › Banns, wo Entbannen wie gewohnt funktioniert.
- **Langsammodus.** Kanal bearbeiten › Langsammodus lässt Leute zwischen Nachrichten warten, von 5 Sekunden bis zu
  einer Stunde; das Nachrichtenfeld zeigt, wie lange noch. Personen mit Nachrichten verwalten werden nicht gebremst.
- **Zurück- und Vorwärts-Maustasten** wechseln zwischen den Kanälen und Spaces, die du besucht hast, wie in einem
  Browser.
- **Datenschutz & Sicherheit** in den Einstellungen: Wähle, wer dir schreiben darf (Leute in deinen Spaces oder
  niemand), wer dich anrufen darf (wie bei Nachrichten oder niemand) und ob andere sehen, dass du tippst. Chats, die
  du schon hast, bleiben offen. Die Liste Blockiert ist von Mein Konto hierher umgezogen.
- **Einen großen Space beruhigen:** Rechtsklick auf einen Space › Datenschutz in diesem Space stoppt DMs und Anrufe
  seiner Mitglieder, außer ihr teilt einen anderen Space.
- **Ein Profil pro Space:** Rechtsklick auf einen Space › Space-Profil bearbeiten gibt dir dort ein anderes Bild und
  Über mich, neben dem Spitznamen und Status, die du schon setzen konntest, mit Vorschau. Nur Leute in diesem Space
  sehen sie; Auf Hauptprofil zurücksetzen geht zu deinen gewohnten zurück.
- **Suchfilter zum Tippen:** from:, in:, has: (image, file, link, video), mentions:, before: / after: / on: ein Datum
  und pinned:. Jeder wird zu einem Chip, mit Vorschlägen für Leute und Kanäle beim Tippen. Wörter in "Anführungszeichen"
  ergeben eine exakte Wortgruppe, -Wort lässt ein Wort aus, und die gesuchten Wörter sind in den Ergebnissen markiert.

### Geändert

- **Der leuchtende Bildschirm-Button öffnet das Teilen-Menü.** Während du teilst, öffnet ein Klick darauf das
  Teilen-Popover, statt die Übertragung zu beenden. Teilen beenden ist seine letzte Zeile und bleibt in den
  Stream-Einstellungen. Die eingebauten Voreinstellungen sind jetzt Text & Details (1080p, 15 fps), Flüssiges Gaming
  (720p, 60 fps) und Wenig Bandbreite (720p, 30 fps).
- **Pin-Notizen können weg.** Fahr über "… hat eine Nachricht angepinnt" und klick auf den Papierkorb, oder
  Rechtsklick › Notiz löschen; wer sie angepinnt hat und alle mit Nachrichten verwalten können das. Eine Nachricht zu
  lösen entfernt jetzt auch ihre Notiz.
- **Leute in Sprachkanälen sind A–Z sortiert**, damit niemand herumspringt, wenn er beitritt, spricht oder live geht.
  Im Anruf bleibt deine eigene Kachel zuerst.
- **Größere Statusabzeichen.** Der Punkt an Avataren ist größer, damit seine Form (Punkt, Mond, Balken, Ring) auf einen
  Blick lesbar ist, nicht nur seine Farbe.
- **Ton der Übertragung an und aus, während du live bist.** In den Stream-Einstellungen schaltet Ton teilen den Ton
  des Bildschirms jetzt sofort stumm oder wieder ein, ohne das Fenster neu zu wählen. Wenn die Übertragung ohne Ton
  gestartet ist, fragt "Erneut mit Ton teilen" noch einmal nach dem Fenster.
- **GIFs bleiben still** im Chat, bis du darauf zeigst oder sie öffnest. Einstellungen › Darstellung › GIFs
  automatisch abspielen bringt die alte Weise zurück.

### Behoben

- **App-Töne spielen auf deinen gewählten Lautsprechern.** Nachrichten-, Beitritts-, Stummschalt- und andere
  Laklak-Töne nutzten den Standardausgang des Systems, auch wenn Einstellungen › Sprachchat & Video einen anderen wählte;
  jetzt folgen sie ihm (außer in Safari, das das nicht kann).

### Für alle, die Laklak betreiben oder bauen

- **Bildschirmübertragungen gehen nur an Leute, die zusehen.** Der Anrufserver leitet eine Übertragung und ihren Ton
  nur an Apps weiter, die sie ansehen wollten; Apps vor 0.15 bekommen noch jede Übertragung, gemischte Versionen
  laufen also weiter.
- **Zwei neue Rollenberechtigungen, Mitglieder stummschalten und Mitglieder verschieben** (Gruppe Sprachchat). Inhaber
  und Administratoren haben sie; gib sie Moderatorrollen in Space-Einstellungen › Rollen. Server-Stummschaltungen
  liegen im Speicher des Servers: Ein Neustart hebt sie auf.
- **Datenbankmigration 0014** läuft beim Start: Kanäle bekommen einen Typ (`text`, `announcement`, `rules`),
  Langsammodus und einen Bot-Fallen-Schalter; Linkvorschauen können entfernt werden. Bisher schreibgeschützte Kanäle
  werden Ankündigungskanäle und behalten, wer dort schreiben darf. `CreateChannel` nimmt `channel_type`;
  `UpdateChannel` nimmt `channel_type`, `slow_mode` (0–21600 Sekunden) und `bot_trap`.
- **Ältere Apps und die Bot-Falle:** Apps von vor diesem Release (Android bis zu seinem nächsten Update) zeigen in
  einem Fallenkanal keine Warnung, ihre Nutzer werden also gebannt, ohne vorher gefragt zu werden. Benenne und
  beschreibe Fallenkanäle, damit niemand aus Versehen schreibt.
- **Der Langsammodus antwortet 429** mit `code: "slow_mode"` und `retry_after_ms`, wenn jemand zu früh schreibt.
  Ältere Apps zeigen die Meldung als Fehler.
- **Such-API-Filter:** `/api/search` nimmt auch `has` (image, file, link, video), `mentions` (eine Nutzer-ID),
  `pinned=true` und `since` / `until` (Unix-ms); `q` versteht "Wortgruppen in Anführungszeichen" und -Wort. `before`
  bleibt der Paging-Cursor.
- **Migration 0015** fügt `members.avatar_id` und `members.about` hinzu (Profil pro Space). `Member` und
  `PATCH /api/spaces/{id}/members/{user}` bekommen `avatar` und `about`.
- **Der Server setzt den Datenschutz durch:** Die synchronisierten Einstellungen `dm_from`, `calls_from` und
  `dm_blocked_spaces` werden beim Öffnen einer DM, bei ihrer ersten Nachricht, bei Anrufen und beim Start eines
  1:1-Anrufs geprüft; Ablehnungen sind 403 mit `code` `dm_closed` oder `call_closed`. Das Speichern der Einstellungen
  behält jetzt die Schlüssel, die eine App nicht sendet, sodass ältere Apps keine Einstellungen mehr löschen, die sie
  nicht kennen; Konten ohne diese Schlüssel behalten die heutigen Regeln.
