export interface FormValues {
  document: 'shell' | 'powershell';
  selected: string[];
  commands: string;
  concurrency: string;
  errors: string;
  timeout: string;
}

export const initialForm: FormValues = {
  document: 'shell',
  selected: [],
  commands: '',
  concurrency: '5',
  errors: '0',
  timeout: '600',
};
