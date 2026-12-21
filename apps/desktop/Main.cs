using System;
using System.IO;
using System.Linq;
using System.Collections.Generic;
using System.Globalization;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Markup;
using System.Windows.Media;
using System.Windows.Media.Media3D;
using Microsoft.Win32;

class Desktop {
    Window window;
    Grid stage;
    Viewport3D scene;
    TextBox[] fields=new TextBox[5];
    ModelVisual3D solid=new ModelVisual3D();
    List<double[]> history=new List<double[]>();
    Plate current;
    int index=-1;
    double yaw=.58, tilt=.67, zoom=1;
    Point last;
    bool busy;
    T Find<T>(string id){return (T)window.FindName(id);}
    Button Btn(string id){return Find<Button>(id);}
    TextBlock Label(string id){return Find<TextBlock>(id);}

    Desktop(){
        using(var stream=typeof(Desktop).Assembly.GetManifestResourceStream("Main.xaml"))
            window=(Window)XamlReader.Load(stream);
        stage=Find<Grid>("Stage");
        scene=Find<Viewport3D>("Scene");
        var names=new[]{"Ширина","Высота","Толщина","Ø отверстий","От края до оси"};
        for(int i=0;i<5;i++){
            var row=new DockPanel{Margin=new Thickness(0,5,0,5)};
            fields[i]=new TextBox{Text=new[]{"80","50","4","6","10"}[i]};
            DockPanel.SetDock(fields[i],Dock.Right);
            row.Children.Add(fields[i]);
            row.Children.Add(new TextBlock{Text=names[i],VerticalAlignment=VerticalAlignment.Center});
            Find<StackPanel>("Fields").Children.Add(row);
        }
        foreach(string ext in Plate.Extensions){
            var b=new Button{Content=ext.ToUpperInvariant(),Margin=new Thickness(2)};
            b.Click+=(s,e)=>Save(ext);
            Find<Panel>("Export").Children.Add(b);
        }
        scene.Children.Add(new ModelVisual3D{Content=new AmbientLight(Color.FromRgb(128,128,128))});
        scene.Children.Add(new ModelVisual3D{Content=new DirectionalLight(Colors.White,new Vector3D(1,2,-3))});
        scene.Children.Add(solid);
        stage.SizeChanged+=(s,e)=>View();
        stage.MouseLeftButtonDown+=(s,e)=>{last=e.GetPosition(stage);stage.CaptureMouse();};
        stage.MouseLeftButtonUp+=(s,e)=>stage.ReleaseMouseCapture();
        stage.MouseMove+=(s,e)=>{
            if(!stage.IsMouseCaptured)return;
            var pt=e.GetPosition(stage);
            yaw+=(pt.X-last.X)*.01;
            tilt=Math.Max(-Math.PI/2,Math.Min(Math.PI/2,tilt+(pt.Y-last.Y)*.01));
            last=pt;View();
        };
        stage.MouseWheel+=(s,e)=>{zoom=Math.Min(8,Math.Max(.2,zoom*Math.Pow(1.15,e.Delta/120.0)));View();};
        Btn("Fit").Click+=(s,e)=>{zoom=1;View();};
        Btn("Iso").Click+=(s,e)=>{yaw=Math.PI/4;tilt=Math.Asin(1/Math.Sqrt(3));zoom=1;View();};
        Btn("TopView").Click+=(s,e)=>{yaw=0;tilt=Math.PI/2;zoom=1;View();};
        Btn("Apply").Click+=async(s,e)=>await Calculate(-1);
        Btn("Undo").Click+=async(s,e)=>await Calculate(index-1);
        Btn("Redo").Click+=async(s,e)=>await Calculate(index+1);
        window.Loaded+=async(s,e)=>await Calculate(-1);
    }
    void View(){
        if(current==null || stage.ActualHeight<=0)return;
        double a=Math.Sin(yaw),b=Math.Cos(yaw),c=Math.Sin(tilt),d=Math.Cos(tilt);
        double length=Math.Sqrt(current.Size.Take(3).Sum(x=>x*x));
        var direction=new Vector3D(-a*d,b*d,-c);
        var pos=new Point3D()-direction*(2*length);
        scene.Camera=new OrthographicCamera(pos,direction,new Vector3D(-a*c,b*c,d),
            length*1.35*Math.Max(1,stage.ActualWidth/stage.ActualHeight)/zoom);
    }
    void Save(string ext){
        var dialog=new SaveFileDialog{FileName="Panel."+ext,Filter=ext.ToUpperInvariant()+"|*."+ext};
        if(dialog.ShowDialog(window)!=true)return;
        try{
            File.WriteAllBytes(dialog.FileName,current.Files[Array.IndexOf(Plate.Extensions,ext)]);
            Label("Status").Text="Сохранено — "+dialog.FileName;
        }catch(Exception e){MessageBox.Show(window,e.Message,"Ошибка записи");}
    }
    void Controls(){
        Find<Panel>("Fields").IsEnabled=Btn("Apply").IsEnabled=!busy;
        Find<Panel>("Export").IsEnabled=!busy&&current!=null;
        Btn("Undo").IsEnabled=!busy&&index>0;
        Btn("Redo").IsEnabled=!busy&&index+1<history.Count;
    }
    async Task Calculate(int target){
        if(busy)return;
        busy=true;Controls();
        var status=Label("Status");
        status.Foreground=Brushes.Teal;status.Text="Построение модели…";
        try{
            var p=target<0?fields.Select(f=>double.Parse(f.Text.Replace(',','.'),NumberStyles.Float,CultureInfo.InvariantCulture)).ToArray():history[target];
            var result=await Task.Run(()=>Plate.Build(p));
            var material=new DiffuseMaterial(new SolidColorBrush(Color.FromRgb(98,164,197)));
            solid.Content=new GeometryModel3D(result.Mesh,material){BackMaterial=material};
            current=result;
            if(target<0){
                history.RemoveRange(index+1,history.Count-index-1);
                history.Add(p);index++;
            }else index=target;
            for(int i=0;i<p.Length;i++)fields[i].Text=p[i].ToString();
            Label("Volume").Text=result.Volume.ToString("N3")+" мм³";
            Label("Distance").Text=(p[0]-2*p[4]).ToString("0.###")+" мм";
            Label("Dimensions").Text=string.Format("{0} × {1} × {2} мм",p[0],p[1],p[2]);
            View();
            status.Text="Готово    /    Одно замкнутое тело    /    Два отверстия    /    Объём проверен";
        }catch(Exception e){
            status.Foreground=Brushes.Firebrick;
            status.Text=(e is FormatException?"Введите числовые размеры.":e.Message)+(current==null?"":" Показана прежняя деталь.");
        }finally{busy=false;Controls();}
    }
    [STAThread] static int Main(string[] args){
        CultureInfo.CurrentCulture=new CultureInfo("ru-RU");
        try{
            var app=new Application();
            var desktop=new Desktop();
            if(args.Contains("--test")){
                foreach(int w in new[]{80,100}){
                    var plate=Plate.Build(new double[]{w,50,4,6,10});
                    if(plate.Mesh.Positions.Count==0 || Math.Abs(plate.Volume-(w*200-72*Math.PI))>.001) return 2;
                }
                try{Plate.Build(new double[]{24,50,4,6,10});return 3;}
                catch(Exception e){if(!e.Message.Contains("пересекаются"))throw;}
                return 0;
            }
            return app.Run(desktop.window);
        }catch(Exception e){
            if(args.Contains("--test"))File.WriteAllText("tmp/desktop-error.txt",e.ToString());
            else MessageBox.Show(e.Message,"Кинетра");
            return 1;
        }
    }
}
