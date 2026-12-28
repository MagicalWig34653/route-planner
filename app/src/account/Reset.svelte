<script lang="ts">
  import Field from '../ui/Field.svelte';
  import Form from '../ui/Form.svelte';
  import Page from '../ui/Page.svelte';
  import { navigate } from '../ui/views.svelte';
  import { api, ApiError } from './api';
  import { Task } from './task.svelte';

  const token = window.location.hash.slice(1);
  const task = new Task();
  let password = $state('');

  async function save() {
    try {
      await api('POST', '/api/password-reset/finish', { token, password });
    } catch (error) {
      if (error instanceof ApiError && error.status === 404) throw new ApiError('Dieser Link gilt nicht mehr. Unter „Anmelden“ kannst du dir einen neuen schicken lassen.', 'not_found');
      throw error;
    }
    navigate('/login');
  }
</script>

<Page title="Neues Passwort" intro="Alle Geräte werden abgemeldet. Zum Anmelden brauchst du weiter den Code aus deiner App.">
  <Form {task} submit={save} action="Passwort sichern">
    <Field label="Neues Passwort" type="password" autocomplete="new-password" hint="Mindestens 12 Zeichen. Ein kurzer Satz lässt sich gut merken." bind:value={password} error={task.field('password')} />
  </Form>
</Page>
