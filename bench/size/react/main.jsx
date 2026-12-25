import { createRoot } from 'react-dom/client';
import App from './App.jsx';
const el=document.createElement('div');
document.body.append(el);
createRoot(el).render(<App />);
