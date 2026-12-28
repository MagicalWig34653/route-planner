// "Bist du das?" before important changes. App.svelte shows the question.
export const confirmation = $state<{ answer: ((confirmed: boolean) => void) | null }>({ answer: null });

export function confirmIdentity() {
  return new Promise<boolean>((resolve) => {
    confirmation.answer = (confirmed) => {
      confirmation.answer = null;
      resolve(confirmed);
    };
  });
}
