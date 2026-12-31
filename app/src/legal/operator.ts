// What admins say about their server, and what it knows itself. Read by everybody, also without an account.
import { api } from '../account/api';

export interface Operator {
  name: string; address: string; email: string;
  access_log: '' | 'none' | 'days'; access_log_days: number | null;
  server_host: string; mail_host: string; storage_host: string;
  feedback_host: string; feedback_assistants: string; feedback_kept: string;
  admin_assistants: string; outside_eu: string; backup_days: number | null; source_url: string;
}
export interface OperatorInfo {
  operator: Operator;
  /** Entries that apply here and are still empty. */
  missing: (keyof Operator)[];
  has_mail: boolean; has_s3: boolean; has_feedback: boolean; has_admin_assistant: boolean;
  version: string;
}

/** The names of the fields, wherever one is asked for or missing. */
export const FIELDS: Record<keyof Operator, string> = {
  name: 'Name', address: 'Anschrift', email: 'E-Mail',
  access_log: 'Protokoll des Webservers', access_log_days: 'Gelöscht nach wie vielen Tagen?',
  server_host: 'Anbieter des Servers', mail_host: 'Anbieter für Mails', storage_host: 'Anbieter des S3-Speichers',
  feedback_host: 'Wer betreibt Todolino?', feedback_assistants: 'KI-Programme in Todolino', feedback_kept: 'Wie lange bleiben Rückmeldungen?',
  admin_assistants: 'KI-Programme der Verwaltung', outside_eu: 'Anbieter außerhalb der EU',
  backup_days: 'Sicherungen gelöscht nach wie vielen Tagen?', source_url: 'Quellcode',
};

export const PROJECT = 'https://github.com/MagicalWig34653/route-planner';

export const loadOperator = () => api<OperatorInfo>('GET', '/api/operator');
