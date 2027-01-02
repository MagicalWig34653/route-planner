<script lang="ts">
  // Fits what the program does today: whoever changes what is stored, sent or deleted changes the words here as well.
  import { session } from '../account/session.svelte';
  import Button from '../ui/Button.svelte';
  import Loaded from '../ui/Loaded.svelte';
  import Note from '../ui/Note.svelte';
  import Page from '../ui/Page.svelte';
  import Section from '../ui/Section.svelte';
  import { navigate } from '../ui/views.svelte';
  import { FIELDS, loadOperator } from './operator';

  const OPEN = 'noch nicht angegeben';
  const days = (n: number) => (n === 1 ? 'einem Tag' : `${n.toLocaleString('de-DE')} Tagen`);
</script>

<Page title="Betreiber und Datenschutz">
  <Loaded load={loadOperator}>
    {#snippet children({ operator: o, missing, ...server })}
      {@const reach = o.email || o.address ? 'an die Adresse oben' : 'an die Person oder Stelle, die diesen Server betreibt'}
      {#if missing.length && session.me?.user.is_admin}
        <Note icon="warning" title="Hier fehlen noch Angaben von dir">{missing.map((name) => FIELDS[name]).join(', ')}</Note>
        <Button look="main" onclick={() => navigate('/server/operator')}>Angaben ausfüllen</Button>
      {/if}

      <Section title="Wer diesen Server betreibt">
        {#if o.name || o.address || o.email}
          <address>
            {#if o.name}<b>{o.name}</b><br />{/if}
            {#if o.address}{o.address}<br />{/if}
            {#if o.email}E-Mail: <a href="mailto:{o.email}">{o.email}</a>{/if}
          </address>
        {/if}
        {#if !o.name || !o.address || !o.email}
          <p>{[!o.name && 'Name', !o.address && 'Anschrift', !o.email && 'E-Mail-Adresse'].filter(Boolean).join(', ')}: {OPEN}.{#if !o.name && !o.address && !o.email}{' '}Vielleicht weiß es, wer dir den Link zu diesem Server gegeben hat.{/if}</p>
        {/if}
        <p>{o.name ? 'Diese Person oder Stelle' : 'Wer den Server betreibt,'} ist für deine Daten auf diesem Server verantwortlich.</p>
      </Section>

      <Section title="Planen ohne Konto">
        <p>Deine Strecke wird in deinem Browser berechnet und bleibt dort. Dein Gerät lädt dafür Kartenstücke, Ortsnamen und Wegedaten von diesem Server. Dabei sieht der Server deine Internetadresse und welche Gegend geladen wird. Die App selbst schreibt darüber kein Protokoll. Sie zählt nur die Datenmenge je Monat.</p>
        <p>
          {#if o.access_log === 'none'}Der Webserver vor der App führt kein Zugriffsprotokoll.
          {:else if o.access_log === 'days' && o.access_log_days}Der Webserver vor der App speichert Internetadresse, Zeitpunkt und aufgerufene Adresse. Die Einträge werden nach {days(o.access_log_days)} gelöscht.
          {:else}Ob der Webserver vor der App ein Zugriffsprotokoll führt, ist {OPEN}.{/if}
        </p>
      </Section>

      <Section title="Links für den Radcomputer">
        <p>Legst du einen Link an, liegt die Datei 30 Tage auf diesem Server. Jeder mit dem Link kann sie öffnen. Eine geöffnete und nicht geänderte Datei geht unverändert mit, auch mit Zeiten oder Trainingsdaten, die darin stehen. Der Link lässt sich nicht vorher beenden, auch nicht durch Löschen des Kontos.</p>
      </Section>

      <Section title="Mit Konto">
        <p>Gespeichert werden dein Name, deine E-Mail-Adresse, deine Anmeldedaten (Passkeys oder ein verschlüsselt abgelegter Prüfwert deines Passworts), deine Routen mit Bildern und Ordnern, deine Ausfahrten, deine geplanten Trainings und Vorlagen mit deinen Notizen, der Tag deines letzten Besuchs, deine angemeldeten Geräte mit Gerätetyp und Land und die Länder, aus denen du dich angemeldet hast. Das Land hilft, fremde Anmeldungen zu erkennen. Es wird auf diesem Server aus der Internetadresse bestimmt. Bei langen Strecken berechnet der Server die Route und bekommt dafür die Punkte.</p>
        <p>Schreibst du bei „Runde finden“ einen Wunsch, speichert der Server den Zeitpunkt, den Verbrauch und die Kosten, damit die Grenze je Monat gilt. Den Text speichert er nicht.</p>
        <p>Wer den Server verwaltet, sieht in der App deinen Namen, deine E-Mail-Adresse und den Tag deines letzten Besuchs, aber weder deine Routen noch dein Training.</p>
        <p>Planst du eine Route mit anderen, sehen sie deinen Namen und die ganze Strecke.</p>
      </Section>

      <Section title="Ausfahrten, auch ohne Konto">
        <p>Sagst du bei einer Ausfahrt zu, speichert der Server deinen Namen, die gewählte Länge und deinen Treffpunkt auf der Strecke. Das sehen alle, die den Link haben. Dein genauer Start bleibt auf deinem Gerät. Mit „Ich komme nicht mit“ löschst du deine Zusage. Geht das nicht mehr, schreib {reach}.</p>
      </Section>

      <Section title="Gruppen">
        <p>Jedes Konto auf diesem Server sieht von jeder Gruppe Name, Beschreibung, Mitgliederzahl und wie man hineinkommt. Gruppen „Nur mit Einladungslink“ sehen nur ihre Mitglieder und wer ihren Link öffnet. Trittst du bei oder fragst an, speichert der Server das. Die Mitglieder sehen deinen Namen, eine Anfrage sehen die Verantwortlichen.</p>
        <p>Schlägst du eine Tour vor, speichert der Server eine Kopie deiner Strecke ab dem Treffpunkt mit Name, Treffpunkt, Radart, Länge, Höhenmetern und Fahrzeit, ohne die Gegend um Anfang und Ende deiner Route. Führt die Strecke unterwegs noch einmal dort vorbei, ist das zu sehen. Bis zur Freigabe sehen die Tour nur du und die Verantwortlichen, auch den Grund einer Rückgabe. Danach sehen sie alle Mitglieder, auch spätere.</p>
      </Section>

      <Section title="Schutz vor Missbrauch">
        <p>Damit niemand Anmeldungen durchprobiert oder den Server überlastet, zählt der Server Versuche. Er speichert dafür nicht deine Internetadresse, sondern einen daraus gebildeten Prüfwert, höchstens einen Tag und bei Links für den Radcomputer 30 Tage.</p>
      </Section>

      <Section title="Warum wir das dürfen">
        <p>Konto, Routen, Training, Links, Ausfahrten und Gruppen: damit du die Funktionen nutzen kannst, die du selbst auswählst (Art. 6 Abs. 1 Buchst. b DSGVO).</p>
        <p>Schutz vor Missbrauch, Hinweise auf fremde Anmeldungen{server.has_feedback ? ', Sicherungen und Rückmeldungen' : ' und Sicherungen'}: unser berechtigtes Interesse an einem sicheren Dienst, der besser wird (Art. 6 Abs. 1 Buchst. f DSGVO).</p>
        <p>Name und E-Mail-Adresse brauchst du für ein Konto, sonst nichts. Ohne Konto kannst du trotzdem planen.</p>
      </Section>

      <Section title="Wer Daten bekommt">
        <ul>
          <li><b>Server:</b> {o.server_host || OPEN}</li>
          <li><b>Mails:</b> {server.has_mail ? o.mail_host || OPEN : 'Dieser Server verschickt keine.'}</li>
          <li><b>Speicher für Karten und Bilder:</b> {server.has_s3 ? o.storage_host || OPEN : 'auf demselben Server'}</li>
          {#if server.has_feedback}
            <li><b>Rückmeldungen:</b> Sie liegen mit deinem Namen, der Seite, der Version und, wenn du es nicht abschaltest, Gerät und Bildschirm als Karte in unserem Aufgabenprogramm. Betrieben von: {o.feedback_host || OPEN}.{#if o.feedback_assistants}{' '}Dort können auch KI-Programme sie lesen: {o.feedback_assistants}.{/if}</li>
          {/if}
          {#if server.has_ai}<li><b>Wünsche bei „Runde finden“:</b> Dein Wunschtext und die Namen der Orte im Umkreis gehen an Anthropic in den USA, außerhalb der EU. Dein Name und dein Standort gehen nicht mit. Ohne Wunsch, nur mit den Knöpfen, geht nichts dorthin.</li>{/if}
          <li><b>Satellitenbilder:</b> Schaltest du sie ein, lädt dein Browser sie direkt von EOX in Österreich. EOX sieht dabei deine Internetadresse und den Kartenausschnitt.</li>
          <li><b>KI-Programme:</b> Verbindest du eines mit deinem Konto, bekommt sein Anbieter, was es nachschlägt. Das können auch Namen und Treffpunkte von Leuten sein, die bei dir mitfahren, und Namen und Touren aus deinen Gruppen. Verbindet die Verwaltung des Servers eines, kann es auch Namen und E-Mail-Adressen aller Konten sehen.
            {#if o.admin_assistants}Die Verwaltung benutzt: {o.admin_assistants}.
            {:else if server.has_admin_assistant}Die Verwaltung hat eines verbunden. Der Anbieter ist {OPEN}.
            {:else}Zurzeit ist dort keines verbunden.{/if}</li>
        </ul>
        {#if o.outside_eu}<p><b>Außerhalb der EU:</b> {o.outside_eu}</p>{/if}
      </Section>

      <Section title="Wie lange">
        <ul>
          <li><b>Konto, Routen und bekannte Länder:</b> bis du dein Konto löschst</li>
          <li><b>Mitgliedschaft in Gruppen und nicht freigegebene Vorschläge:</b> bis du die Gruppe verlässt oder dein Konto löschst</li>
          <li><b>Touren in Gruppen:</b> Freigegebene Touren bleiben in der Gruppe, auch wenn du sie verlässt, bis jemand sie löscht oder du dein Konto löschst. Name, Beschreibung und Ordner einer Gruppe bleiben, solange noch jemand in ihr ist.</li>
          <li><b>Angemeldete Geräte und KI-Verbindungen:</b> bis du sie beendest, sonst 400 Tage nach der letzten Nutzung</li>
          <li><b>Ausfahrten mit allen Zusagen:</b> 14 Tage nach dem Start der Ausfahrt</li>
          <li><b>Wünsche bei „Runde finden“:</b> Zeitpunkt, Verbrauch und Kosten 13 Monate</li>
          <li><b>Runden, die ein KI-Programm vorgeschlagen hat:</b> einen Tag</li>
          <li><b>Einladungen:</b> 14 Tage, benutzte werden früher gelöscht</li>
          <li><b>Links für den Radcomputer:</b> 30 Tage</li>
          {#if server.has_feedback}<li><b>Rückmeldungen:</b> {o.feedback_kept ? `${o.feedback_kept}, auch nach dem Löschen des Kontos` : OPEN}</li>{/if}
          <li><b>Sicherungen der Datenbank:</b> {o.backup_days ? `gelöscht nach ${days(o.backup_days)}, auch nach dem Löschen des Kontos` : OPEN}</li>
        </ul>
      </Section>

      <Section title="Was auf deinem Gerät liegt">
        <p>Ein Cookie hält dich angemeldet. Im Browser liegen außerdem deine Einstellungen, der letzte Kartenausschnitt, deine letzte Strecke, ein Training, das du noch nicht gesichert hast, und Routen und Ausfahrten für unterwegs ohne Netz.</p>
        <p>Beim Abmelden verschwinden die gespeicherten Routen und Ausfahrten und das nicht gesicherte Training. Die letzte Strecke und der Kartenausschnitt bleiben, bis du die Daten dieser Seite im Browser löschst. Werbung und Auswertung deines Verhaltens gibt es nicht.</p>
      </Section>

      <Section title="Deine Rechte">
        <p>Du kannst Auskunft, Berichtigung, Löschung und Einschränkung verlangen und deine Daten mitnehmen, soweit die gesetzlichen Voraussetzungen vorliegen. Schreib dafür {reach}. Routen herunterladen und dein Konto löschen kannst du selbst unter „Konto“. Du kannst dich auch bei einer Datenschutz-Aufsichtsbehörde beschweren.</p>
      </Section>

      <Section title="Dein Widerspruchsrecht">
        <p>Wo wir uns auf ein berechtigtes Interesse stützen, kannst du jederzeit aus Gründen widersprechen, die sich aus deiner besonderen Situation ergeben. Eine formlose {o.email ? 'E-Mail' : 'Nachricht'} genügt.</p>
        <p>Entscheidungen, die ein Programm allein über dich trifft und die rechtliche Folgen für dich haben, gibt es hier nicht.</p>
      </Section>
    {/snippet}
  </Loaded>
</Page>

<style>
  address { font-style: normal; overflow-wrap: anywhere; }
  address a { display: inline-block; padding: 0.55rem 0; }
  ul { display: grid; gap: 0.6rem; }
  li, p { overflow-wrap: anywhere; }
</style>
