"""Кинетра desktop, standalone Windows and Linux edition."""
import math
import os
import sys
import tempfile
import tkinter as tk
from dataclasses import asdict
from pathlib import Path
from tkinter import filedialog, messagebox

from geometry import Plate
from step_writer import step

INK, DARK, TEAL, PAPER = '#19374a', '#102f43', '#007a70', '#edf3f6'
FONT = 'Segoe UI' if sys.platform == 'win32' else 'DejaVu Sans'


def save_file(path, data):
    with tempfile.NamedTemporaryFile(dir=path.parent,delete=False) as out:
        temp = Path(out.name)
        try:
            out.write(data)
            out.flush()
            os.fsync(out.fileno())
            out.close()
            os.replace(temp,path)
        finally:
            temp.unlink(missing_ok=True)


class Studio:
    def __init__(self, root):
        self.root = root
        root.title('Кинетра   /   Параметрическая деталь')
        root.geometry('1120x710')
        root.minsize(830,580)
        root.option_add('*Font', '{'+FONT+'} 10')
        root.configure(bg='white')
        self.history = [Plate()]
        self.index = 0
        self.saved = self.model
        self.path = None
        self.fields = []
        self.pending = False
        bar = tk.Frame(root,bg=DARK,padx=19,pady=11)
        bar.pack(fill='x')
        assets = Path(__file__).resolve().parent
        if not (assets / 'kinetra-logo.png').is_file():
            assets = assets.parent.parent / 'assets' / 'ui'
        self.logo = tk.PhotoImage(file=str(assets / 'kinetra-logo.png')).subsample(2)
        self.icon = tk.PhotoImage(file=str(assets / 'kinetra-icon.png'))
        root.iconphoto(True, self.icon)
        tk.Label(bar, image=self.logo, bg='white').pack(side='left')
        tk.Label(bar,text='   /   Пластина с отверстиями',fg='#ccdee6',bg=DARK).pack(side='left')
        self.button(bar,'Сохранить',self.save,True).pack(side='right',padx=4)
        self.button(bar,'Открыть',self.open).pack(side='right',padx=5)
        self.status = tk.Label(root,bg='#e1eeef',fg=INK,padx=16,pady=8,anchor='w')
        self.status.pack(side='bottom',fill='x')
        left = tk.Frame(root,bg='white',padx=18,pady=14)
        left.pack(side='left',fill='y')
        def title(text):
            tk.Label(left,text=text,bg='white',fg=INK,font=(FONT,12,'bold')).pack(anchor='w',pady=(4,9))
        title('Параметры · мм')
        for name in ['Ширина','Высота','Толщина','Ø отверстий','От края до оси']:
            row=tk.Frame(left,bg='white')
            row.pack(fill='x',pady=4)
            tk.Label(row,text=name,fg=INK,bg='white').pack(side='left')
            field=tk.Entry(row,width=11,justify='right',fg=INK,relief='flat',
                           highlightthickness=1,highlightbackground='#c8d8df',highlightcolor=TEAL)
            field.pack(side='right',ipady=4,padx=(12,0))
            field.bind('<Return>',lambda e:self.apply())
            self.fields.append(field)
        self.button(left,'Перестроить',self.apply,True).pack(fill='x',pady=(10,6))
        row=tk.Frame(left,bg='white')
        row.pack(fill='x')
        self.undo=self.button(row,'Отменить',lambda:self.go(-1))
        self.redo=self.button(row,'Повторить',lambda:self.go(1))
        self.undo.pack(side='left',fill='x',expand=True,padx=(0,3))
        self.redo.pack(side='left',fill='x',expand=True,padx=(3,0))
        self.info=tk.Label(left,fg=INK,bg='white',justify='left',anchor='w')
        self.info.pack(fill='x',pady=14)
        title('Экспорт модели')
        row=tk.Frame(left,bg='white')
        row.pack(fill='x')
        for ext in ['STEP','STL']:
            self.button(row,ext,lambda fmt=ext:self.export(fmt)).pack(side='left',expand=True,fill='x',padx=2)
        right=tk.Frame(root,bg=PAPER)
        right.pack(fill='both',expand=True)
        nav=tk.Frame(right,bg=PAPER)
        nav.pack(anchor='w',padx=14,pady=14)
        for text,cmd in [('Изометрия',lambda:self.view(.785398,.61548)),
                         ('Сверху',lambda:self.view(0,math.pi/2)),
                         ('Вписать',lambda:self.view(self.yaw,self.tilt))]:
            self.button(nav,text,cmd).pack(side='left',padx=3)
        tk.Label(right,text='Вращение мышью    ·    Масштаб колесом',fg='#506a79',bg=PAPER).pack(side='bottom',pady=16)
        self.canvas=tk.Canvas(right,bg=PAPER,highlightthickness=0)
        self.canvas.pack(fill='both',expand=True)
        self.canvas.bind('<Configure>',lambda e:self.draw())
        self.canvas.bind('<ButtonPress-1>',self.press)
        self.canvas.bind('<B1-Motion>',self.drag)
        self.canvas.bind('<MouseWheel>',lambda e:self.scale(1.12 if e.delta>0 else 1/1.12))
        self.canvas.bind('<Button-4>',lambda e:self.scale(1.12))
        self.canvas.bind('<Button-5>',lambda e:self.scale(1/1.12))
        root.bind('<Control-s>',lambda e:self.save())
        root.bind('<Control-o>',lambda e:self.open())
        root.protocol('WM_DELETE_WINDOW',self.close)
        self.view(.56,.68)
        self.refresh()

    @staticmethod
    def button(parent,label,cmd,primary=False):
        return tk.Button(parent,text=label,command=cmd,relief='flat',bd=0,padx=12,pady=7,
                         fg='white' if primary else INK,bg=TEAL if primary else '#dee9ee',
                         activebackground='#a1e2d5',cursor='hand2')

    @property
    def model(self):
        return self.history[self.index]

    def read(self):
        try:
            values=[float(f.get().replace(',','.')) for f in self.fields]
        except ValueError:
            raise ValueError('Введите числовые размеры.')
        return Plate(*values)

    def apply(self):
        try:
            p=self.read()
        except ValueError as exc:
            self.status.config(text=str(exc)+'  Показана прежняя деталь.',fg='#a03424')
            return False
        if p!=self.model:
            self.history[self.index+1:]=[p]
            self.index+=1
        self.refresh()
        return True

    def go(self,delta):
        if 0<=self.index+delta<len(self.history):
            self.index+=delta
            self.refresh()

    def refresh(self):
        p=self.model
        for field,v in zip(self.fields,asdict(p).values()):
            field.delete(0,'end')
            field.insert(0,str(v).removesuffix('.0').replace('.',','))
        self.undo.config(state='normal' if self.index else 'disabled')
        self.redo.config(state='normal' if self.index+1<len(self.history) else 'disabled')
        self.info.config(text=f'Межосевое    {p.distance:.6g} мм\nОбъём    {p.volume:,.3f} мм³'.replace(',',' ').replace('.',','))
        name=self.path.name if self.path else 'Новая деталь'
        self.status.config(text=f'{name}   /   {p.width:g} × {p.height:g} × {p.thickness:g} мм   /   2 отверстия',fg=TEAL)
        self.root.title('Кинетра   /   '+name+(' *' if p!=self.saved else ''))
        self.draw()

    def changed(self):
        try:
            return self.saved!=self.model or self.read()!=self.model
        except ValueError:
            return True

    def discard(self):
        if not self.changed():
            return True
        answer=messagebox.askyesnocancel('Кинетра','Сохранить изменения детали?')
        return answer is False or (answer is True and self.save())

    def close(self):
        if self.discard():
            self.root.destroy()

    def open(self):
        name=filedialog.askopenfilename(filetypes=[('Кинетра','*.sldrcad')])
        if not name:
            return
        try:
            path=Path(name)
            if path.stat().st_size>65536:
                raise ValueError('Слишком большой файл параметров.')
            p=Plate.load(path.read_text(encoding='utf-8-sig'))
        except (OSError,ValueError,RecursionError) as exc:
            messagebox.showerror('Ошибка чтения',str(exc))
            return
        if self.discard():
            self.path,self.saved=path,p
            self.history,self.index=[p],0
            self.refresh()

    def save(self):
        return self.export('SLDRCAD')

    def export(self,fmt):
        if not self.apply():
            return False
        ext='.'+fmt.lower()
        name=filedialog.asksaveasfilename(defaultextension=ext,filetypes=[(fmt,'*'+ext)],
            initialfile=(self.path.stem if self.path else 'Пластина')+ext)
        if not name:
            return False
        try:
            data={'STL':self.model.stl,'STEP':lambda:step(self.model).encode('ascii'),
                  'SLDRCAD':lambda:self.model.dump().encode('utf-8')}[fmt]()
            save_file(Path(name),data)
        except (OSError,ValueError) as exc:
            messagebox.showerror('Ошибка сохранения',str(exc))
            return False
        if fmt=='SLDRCAD':
            self.path,self.saved=Path(name),self.model
            self.refresh()
        self.status.config(text='Сохранено — '+name)
        return True

    def view(self,yaw,tilt):
        self.yaw,self.tilt,self.zoom=yaw,tilt,1
        self.draw()

    def press(self,e):
        self.last=e.x,e.y

    def drag(self,e):
        self.yaw+=(e.x-self.last[0])*.009
        self.tilt=max(-math.pi/2,min(math.pi/2,self.tilt+(e.y-self.last[1])*.009))
        self.press(e)
        self.draw()

    def scale(self,k):
        self.zoom=max(.15,min(8,self.zoom*k))
        self.draw()

    def draw(self):
        cv=self.canvas
        cv.delete('all')
        W,H=cv.winfo_width(),cv.winfo_height()
        if min(W,H)<5:
            return
        for x in range(W//2%32,W,32):
            cv.create_line(x,0,x,H,fill='#e3ecef')
        for y in range(H//2%32,H,32):
            cv.create_line(0,y,W,y,fill='#e3ecef')
        p=self.model
        w,h,t=p.width,p.height,p.thickness
        a,b=math.sin(self.yaw),math.cos(self.yaw)
        c,d=math.sin(self.tilt),math.cos(self.tilt)
        k=.78*self.zoom*min(W,H)/math.hypot(w,h,t)
        def project(pt,z):
            x,y=pt[0]-w/2,pt[1]-h/2
            return W/2+k*(x*b+y*a),H/2-k*((y*b-x*a)*c+(z-t/2)*d)
        def wall(u,v,col,edge=''):
            cv.create_polygon(project(u,0),project(v,0),project(v,t),project(u,t),
                              fill=col,outline=edge or col)
        z=t if c>=0 else 0
        rect=[(0,0),(w,0),(w,h),(0,h)]
        rings=list(p.rings(96))
        # Inner walls first. The outer walls occlude them at grazing angles.
        for ring in rings:
            for u,v in zip(ring,ring[1:]+ring[:1]):
                dx,dy=v[0]-u[0],v[1]-u[1]
                facing=-(a*dy+b*dx)/math.hypot(dx,dy)
                if facing>0:
                    lum=int(48+42*facing)
                    wall(u,v,'#%02x%02x%02x'%(lum-20,lum+26,lum+48))
        for i,col in enumerate(['#47849e','#346781','#47849e','#346781']):
            if [b,a,-b,-a][i]>0:
                wall(rect[i],rect[(i+1)%4],col,'#275570')
        if abs(c)>.00001:
            # Even-odd contour with a doubled bridge to each hole.
            shape=rect+[rect[0]]
            for ring in rings:
                shape+=ring[::-1]+[ring[-1],rect[0]]
            cv.create_polygon([project(q,z) for q in shape],fill='#8ec4d9')
            for loop in [rect]+rings:
                cv.create_line([project(q,z) for q in loop+[loop[0]]],fill='#285e78',width=1.3)
        cv.create_text(18,H-16,text='мм',anchor='w',fill='#607b8b')


if __name__=='__main__':
    root=tk.Tk()
    ui=Studio(root)
    if '--test' in sys.argv:
        root.update()
        ui.fields[0].delete(0,'end')
        ui.fields[0].insert(0,'100')
        assert ui.apply() and ui.model.distance==80
        ui.go(-1)
        assert ui.model==Plate()
        ui.go(1)
        assert Plate.load(ui.model.dump())==ui.model
        assert ui.model.stl() and 'CYLINDRICAL_SURFACE' in step(ui.model)
        root.destroy()
    else:
        root.mainloop()
