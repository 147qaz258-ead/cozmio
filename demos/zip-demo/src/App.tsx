import { useState } from 'react';
import { Sidebar } from './components/Sidebar';
import { TitleBar } from './components/TitleBar';
import { ChatView } from './views/ChatView';
import { HomeView } from './views/HomeView';
import { MarketView } from './views/MarketView';
import { OfficeView } from './views/OfficeView';
import { DeviceView } from './views/DeviceView';

export default function App() {
  const [activePage, setActivePage] = useState('home');

  return (
    <div className="flex h-screen bg-background text-fg font-body overflow-hidden">
      <Sidebar activePage={activePage} onChangePage={setActivePage} />
      <div className="flex-1 flex flex-col min-w-0 h-full relative bg-background">
        <TitleBar />
        <main className="flex-1 overflow-hidden flex relative">
          {activePage === 'home' && <HomeView />}
          {activePage === 'chat' && <ChatView />}
          {activePage === 'office' && <OfficeView />}
          {activePage === 'device' && <DeviceView />}
          {activePage === 'market' && <MarketView />}
        </main>
      </div>
    </div>
  );
}
